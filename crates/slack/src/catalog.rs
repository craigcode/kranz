//! Pure Slack routing over the operator-owned repository catalog.

use crate::bridge::{SharedAffinities, SharedThreads};
use crate::host::SharedHost;
use anyhow::{anyhow, Result};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SlackRoute {
    pub team_id: String,
    pub channel_id: String,
}

#[derive(Clone)]
pub struct SlackRepo {
    pub id: String,
    pub root: PathBuf,
    pub display_name: String,
    pub routes: Vec<SlackRoute>,
    pub allow_users: Vec<String>,
    pub available: bool,
    pub host: Option<SharedHost>,
    pub unavailable_reason: Option<String>,
    /// Mirrors `host.defaultRepo`. Only user-scoped read-only surfaces (App
    /// Home) route here — commands in channels must stay explicit.
    pub default: bool,
}

impl SlackRepo {
    pub fn is_healthy(&self) -> bool {
        self.available && self.unavailable_reason.is_none()
    }

    pub fn primary_route(&self) -> Option<&SlackRoute> {
        self.routes.first()
    }
}

#[derive(Clone)]
pub struct SlackCatalog {
    repos: Arc<BTreeMap<String, Arc<SlackRepo>>>,
    channels: Arc<HashMap<(String, String), String>>,
    /// Every team id a configured route names. Empty when no repo has a
    /// route, in which case no team is pinned.
    teams: Arc<HashSet<String>>,
    affinities: SharedAffinities,
}

pub struct ResolvedEnvelope {
    pub repo: Arc<SlackRepo>,
    pub envelope: Value,
    pub team_id: String,
    pub channel_id: String,
}

impl SlackCatalog {
    pub fn new(repos: Vec<SlackRepo>, affinity_path: PathBuf) -> Result<Self> {
        if repos.is_empty() {
            return Err(anyhow!("Slack repository catalog is empty"));
        }
        let mut by_id = BTreeMap::new();
        let mut channels = HashMap::new();
        for repo in repos {
            if by_id.contains_key(&repo.id) {
                return Err(anyhow!("duplicate Slack repository id '{}'", repo.id));
            }
            for route in &repo.routes {
                let key = (route.team_id.clone(), route.channel_id.clone());
                if let Some(existing) = channels.insert(key.clone(), repo.id.clone()) {
                    return Err(anyhow!(
                        "Slack route {}/{} maps to both '{}' and '{}'",
                        key.0,
                        key.1,
                        existing,
                        repo.id
                    ));
                }
            }
            by_id.insert(repo.id.clone(), Arc::new(repo));
        }
        let affinities = SharedAffinities::load(affinity_path)?;
        for repo in by_id.values() {
            if let Some(route) = repo.primary_route() {
                let imported = affinities.migrate_legacy(
                    &repo.root,
                    &repo.id,
                    &route.team_id,
                    &route.channel_id,
                )?;
                if imported > 0 {
                    tracing::info!(repo = %repo.id, imported, "migrated legacy Slack thread affinity");
                }
            }
        }
        let teams = channels.keys().map(|(team, _)| team.clone()).collect();
        Ok(Self {
            repos: Arc::new(by_id),
            channels: Arc::new(channels),
            teams: Arc::new(teams),
            affinities,
        })
    }

    pub fn repos(&self) -> impl Iterator<Item = Arc<SlackRepo>> + '_ {
        self.repos.values().cloned()
    }

    pub fn scoped_threads(&self, repo_id: &str, team_id: &str, channel_id: &str) -> SharedThreads {
        SharedThreads::catalog(&self.affinities, repo_id, team_id, channel_id)
    }

    pub fn resolve_envelope(&self, envelope: &Value) -> Result<Option<ResolvedEnvelope>> {
        let mut envelope = envelope.clone();
        let coordinates = Coordinates::from_envelope(&envelope);

        // The configured routes name the workspace(s) this bridge serves.
        // Fail closed whenever teams are configured: both an unconfigured
        // `team_id` AND a missing `team_id` (or an external Slack Connect
        // `event.user_team` / `event.source_team` / `event.team`) are dropped
        // before affinity, modal metadata, App Home, or `repo:<id>` can route.
        if !self.teams.is_empty() {
            match coordinates.team_id.as_deref() {
                Some(team) if self.teams.contains(team) => {}
                Some(team) => {
                    tracing::warn!(team, "slack envelope from an unconfigured team dropped");
                    return Ok(None);
                }
                None => {
                    tracing::warn!("slack envelope missing authenticated team_id dropped");
                    return Ok(None);
                }
            }
            if let Some(ext_team) = coordinates.event_user_team.as_deref() {
                if !self.teams.contains(ext_team) {
                    tracing::warn!(
                        team = ext_team,
                        "slack envelope from an external Slack Connect team dropped"
                    );
                    return Ok(None);
                }
            }
        }

        if let (Some(team), Some(channel), Some(thread)) = (
            coordinates.team_id.as_deref(),
            coordinates.channel_id.as_deref(),
            coordinates.thread_ts.as_deref(),
        ) {
            if let Some(target) = self.affinities.target_for(team, channel, thread) {
                return self.finish(
                    &target.repo_id,
                    envelope,
                    Some(team.to_string()),
                    Some(channel.to_string()),
                );
            }
        }

        if let Some(repo_id) = metadata_repo_id(&envelope) {
            return self.finish(
                &repo_id,
                envelope,
                coordinates.team_id,
                coordinates.channel_id,
            );
        }

        if let Some(repo_id) = strip_explicit_repo(&mut envelope) {
            return self.finish(
                &repo_id,
                envelope,
                coordinates.team_id,
                coordinates.channel_id,
            );
        }

        // App Home is user-scoped: its channel is a Slack DM coordinate, not
        // a repository route. The read-only render follows `host.defaultRepo`
        // before a channel mapping can select another repo.
        if app_home_envelope(&envelope) {
            if let Some(repo) = self.repos.values().find(|repo| repo.default) {
                let id = repo.id.clone();
                return self.finish(&id, envelope, coordinates.team_id, coordinates.channel_id);
            }
            if self.repos.len() == 1 {
                let id = self.repos.values().next().unwrap().id.clone();
                return self.finish(&id, envelope, coordinates.team_id, coordinates.channel_id);
            }
            return Err(anyhow!(
                "App Home cannot pick among several repositories; set host.defaultRepo to choose \
                 which repository the Home tab shows"
            ));
        }

        if let (Some(team), Some(channel)) = (
            coordinates.team_id.as_deref(),
            coordinates.channel_id.as_deref(),
        ) {
            if let Some(repo_id) = self.channels.get(&(team.to_string(), channel.to_string())) {
                return self.finish(
                    repo_id,
                    envelope,
                    Some(team.to_string()),
                    Some(channel.to_string()),
                );
            }
        }

        // An unmapped channel never selects a repository by elimination: a
        // lone healthy repo is still one the channel was not given.
        if envelope.get("envelope_id").is_none() {
            return Ok(None);
        }
        // An ordinary message in an unmapped channel is not addressed to
        // kranz, so it gets no reply. Explicit commands keep the refusal.
        if envelope.get("type").and_then(Value::as_str) == Some("events_api") {
            return Ok(None);
        }
        Err(anyhow!(
            "this channel is not mapped to a repository; start the command with `repo:<id>`. \
             Valid repositories: {}",
            self.valid_ids()
        ))
    }

    fn finish(
        &self,
        repo_id: &str,
        envelope: Value,
        team_id: Option<String>,
        channel_id: Option<String>,
    ) -> Result<Option<ResolvedEnvelope>> {
        let repo = self.repos.get(repo_id).cloned().ok_or_else(|| {
            anyhow!(
                "unknown repository '{repo_id}'. Valid repositories: {}",
                self.valid_ids()
            )
        })?;
        if !repo.is_healthy() {
            return Err(anyhow!(
                "repository '{}' is unavailable: {}",
                repo.id,
                repo.unavailable_reason.as_deref().unwrap_or("unavailable")
            ));
        }
        let primary = repo.primary_route();
        let team_id = team_id
            .or_else(|| primary.map(|route| route.team_id.clone()))
            .unwrap_or_default();
        let channel_id = channel_id
            .or_else(|| primary.map(|route| route.channel_id.clone()))
            .unwrap_or_default();
        Ok(Some(ResolvedEnvelope {
            repo,
            envelope,
            team_id,
            channel_id,
        }))
    }

    fn valid_ids(&self) -> String {
        self.repos.keys().cloned().collect::<Vec<_>>().join(", ")
    }
}

#[derive(Default)]
struct Coordinates {
    team_id: Option<String>,
    event_user_team: Option<String>,
    channel_id: Option<String>,
    thread_ts: Option<String>,
}

impl Coordinates {
    fn from_envelope(envelope: &Value) -> Self {
        let payload = envelope.get("payload").unwrap_or(&Value::Null);
        let event = payload.get("event").unwrap_or(&Value::Null);
        let metadata = modal_metadata(payload);
        // Extract team_id ONLY from Slack-authenticated payload fields —
        // never from `view.private_metadata.teamId` (client/modal data).
        // Supports Enterprise Grid org-wide apps (`payload.user.team_id`,
        // `payload.authorizations[0].team_id`) where `payload.team` may be null.
        let auth_team = payload
            .get("authorizations")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(|first| string_at(first, &["team_id"]));
        let team_id = string_at(payload, &["team_id"])
            .or_else(|| string_at(payload, &["team", "id"]))
            .or_else(|| string_at(payload, &["user", "team_id"]))
            .or(auth_team);
        // On Slack Connect shared channels, inspect the event's originating
        // user/source team so external-workspace messages cannot cross routes.
        let event_user_team = string_at(event, &["user_team"])
            .or_else(|| string_at(event, &["source_team"]))
            .or_else(|| string_at(event, &["team"]));
        Self {
            team_id,
            event_user_team,
            channel_id: string_at(payload, &["channel_id"])
                .or_else(|| string_at(payload, &["channel", "id"]))
                .or_else(|| string_at(payload, &["container", "channel_id"]))
                .or_else(|| string_at(event, &["channel"]))
                .or_else(|| {
                    metadata
                        .as_ref()
                        .and_then(|value| string_at(value, &["channel"]))
                }),
            thread_ts: string_at(payload, &["thread_ts"])
                .or_else(|| string_at(payload, &["container", "thread_ts"]))
                .or_else(|| string_at(payload, &["message", "thread_ts"]))
                .or_else(|| string_at(payload, &["message", "ts"]))
                .or_else(|| string_at(event, &["thread_ts"])),
        }
    }
}

fn string_at(value: &Value, path: &[&str]) -> Option<String> {
    let mut cursor = value;
    for component in path {
        cursor = cursor.get(*component)?;
    }
    cursor
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn modal_metadata(payload: &Value) -> Option<Value> {
    let text = payload.get("view")?.get("private_metadata")?.as_str()?;
    serde_json::from_str(text).ok()
}

fn metadata_repo_id(envelope: &Value) -> Option<String> {
    let payload = envelope.get("payload")?;
    modal_metadata(payload).and_then(|value| string_at(&value, &["repoId"]))
}

fn strip_explicit_repo(envelope: &mut Value) -> Option<String> {
    if envelope.get("type").and_then(Value::as_str) != Some("slash_commands") {
        return None;
    }
    let text = envelope.get("payload")?.get("text")?.as_str()?.trim();
    let mut parts = text.splitn(2, char::is_whitespace);
    let selector = parts.next()?;
    let repo_id = selector.strip_prefix("repo:")?.trim().to_string();
    if repo_id.is_empty() {
        return None;
    }
    let rest = parts.next().unwrap_or("").trim().to_string();
    envelope["payload"]["text"] = Value::String(rest);
    Some(repo_id)
}

fn app_home_envelope(envelope: &Value) -> bool {
    envelope
        .pointer("/payload/event/type")
        .and_then(Value::as_str)
        == Some("app_home_opened")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    /// `parent` is the calling test's own temp directory, so the repo root
    /// is removed with it.
    fn repo(
        parent: &std::path::Path,
        id: &str,
        team: &str,
        channel: &str,
        healthy: bool,
    ) -> SlackRepo {
        SlackRepo {
            id: id.into(),
            root: tempfile::tempdir_in(parent).unwrap().keep(),
            display_name: id.into(),
            routes: vec![SlackRoute {
                team_id: team.into(),
                channel_id: channel.into(),
            }],
            allow_users: Vec::new(),
            available: healthy,
            host: None,
            unavailable_reason: (!healthy).then(|| "missing".into()),
            default: false,
        }
    }

    fn slash(text: &str, team: &str, channel: &str) -> Value {
        json!({
            "type": "slash_commands",
            "envelope_id": "e1",
            "payload": {
                "command": "/kranz",
                "text": text,
                "team_id": team,
                "channel_id": channel,
                "response_url": "https://example.invalid/response"
            }
        })
    }

    #[test]
    fn explicit_repo_precedes_channel_and_is_removed_before_action_routing() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", true),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        let resolved = catalog
            .resolve_envelope(&slash("repo:beta status", "T1", "CA"))
            .unwrap()
            .unwrap();
        assert_eq!(resolved.repo.id, "beta");
        assert_eq!(resolved.envelope["payload"]["text"], "status");
    }

    fn app_home(user: &str) -> Value {
        json!({
            "type": "events_api",
            "envelope_id": "e-home",
            "payload": {
                "team_id": "T1",
                "event": {
                    "type": "app_home_opened",
                    "user": user,
                    "channel": "D-HOME",
                }
            }
        })
    }

    #[test]
    fn app_home_follows_default_repo_when_several_are_healthy() {
        let tmp = tempdir().unwrap();
        let mut beta = repo(tmp.path(), "beta", "T1", "CB", true);
        beta.default = true;
        let catalog = SlackCatalog::new(
            vec![repo(tmp.path(), "alpha", "T1", "CA", true), beta],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        let resolved = catalog.resolve_envelope(&app_home("U1")).unwrap().unwrap();
        assert_eq!(resolved.repo.id, "beta");
    }

    #[test]
    fn app_home_default_precedes_channel_and_healthy_repo_fallbacks() {
        let tmp = tempdir().unwrap();
        let mut beta = repo(tmp.path(), "beta", "T1", "CB", false);
        beta.default = true;
        let catalog = SlackCatalog::new(
            vec![repo(tmp.path(), "alpha", "T1", "D-HOME", true), beta],
            tmp.path().join("affinity.json"),
        )
        .unwrap();

        let error = catalog.resolve_envelope(&app_home("U1")).err().unwrap();

        assert!(error
            .to_string()
            .contains("repository 'beta' is unavailable"));
    }

    #[test]
    fn app_home_without_default_uses_the_only_repository() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![repo(tmp.path(), "alpha", "T1", "CA", true)],
            tmp.path().join("affinity.json"),
        )
        .unwrap();

        let resolved = catalog.resolve_envelope(&app_home("U1")).unwrap().unwrap();

        assert_eq!(resolved.repo.id, "alpha");
    }

    #[test]
    fn app_home_without_default_refuses_and_names_the_config_key() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", true),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        let error = catalog.resolve_envelope(&app_home("U1")).err().unwrap();
        assert!(error.to_string().contains("host.defaultRepo"));
    }

    #[test]
    fn exact_channel_routes_and_an_unmapped_channel_is_refused() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", true),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        assert_eq!(
            catalog
                .resolve_envelope(&slash("status", "T1", "CB"))
                .unwrap()
                .unwrap()
                .repo
                .id,
            "beta"
        );
        assert!(catalog
            .resolve_envelope(&slash("status", "T1", "CZ"))
            .err()
            .unwrap()
            .to_string()
            .contains("not mapped to a repository"));
    }

    /// A lone healthy repo is not a route: a channel the operator never
    /// mapped must not reach it, whether the catalog holds one repo or one
    /// healthy repo among several.
    #[test]
    fn unmapped_channel_never_falls_back_to_the_sole_healthy_repo() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", false),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        assert!(catalog
            .resolve_envelope(&slash("status", "T1", "CZ"))
            .err()
            .unwrap()
            .to_string()
            .contains("not mapped to a repository"));

        let catalog = SlackCatalog::new(
            vec![repo(tmp.path(), "alpha", "T1", "CA", true)],
            tmp.path().join("affinity-one.json"),
        )
        .unwrap();
        assert!(catalog
            .resolve_envelope(&slash("status", "T1", "CZ"))
            .is_err());
        // Explicit selection is unchanged.
        assert_eq!(
            catalog
                .resolve_envelope(&slash("repo:alpha status", "T1", "CZ"))
                .unwrap()
                .unwrap()
                .repo
                .id,
            "alpha"
        );
    }

    fn channel_message(team: &str, channel: &str) -> Value {
        json!({
            "type": "events_api",
            "envelope_id": "e-message",
            "payload": {
                "team_id": team,
                "event": {
                    "type": "message",
                    "channel": channel,
                    "ts": "100.2",
                    "user": "U1",
                    "text": "lunch?"
                }
            }
        })
    }

    /// A plain message in an unmapped channel is not a kranz command: it
    /// resolves to nothing, so the bridge sends no reply listing repo ids.
    #[test]
    fn plain_message_in_an_unmapped_channel_gets_no_reply() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", true),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        assert!(catalog
            .resolve_envelope(&channel_message("T1", "CZ"))
            .unwrap()
            .is_none());
        // The same channel still refuses an explicit command out loud.
        assert!(catalog
            .resolve_envelope(&slash("status", "T1", "CZ"))
            .is_err());
    }

    /// Envelopes from a team no route names are dropped, even with an
    /// explicit `repo:<id>` or a channel id that matches a mapped one.
    #[test]
    fn envelope_from_an_unconfigured_team_is_dropped() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", true),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        assert!(catalog
            .resolve_envelope(&slash("repo:beta status", "T9", "CA"))
            .unwrap()
            .is_none());
        assert!(catalog
            .resolve_envelope(&slash("status", "T9", "CB"))
            .unwrap()
            .is_none());
        assert!(catalog
            .resolve_envelope(&slash("repo:beta status", "T1", "CA"))
            .unwrap()
            .is_some());
    }

    #[test]
    fn unavailable_explicit_target_never_falls_back() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", false),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();
        assert!(catalog
            .resolve_envelope(&slash("repo:beta status", "T1", "CA"))
            .err()
            .unwrap()
            .to_string()
            .contains("unavailable"));
    }

    #[test]
    fn thread_affinity_precedes_the_current_channel_mapping() {
        let tmp = tempdir().unwrap();
        let affinity_path = tmp.path().join("affinity.json");
        let mut affinities = crate::threads::AffinityMap::default();
        affinities.set("T1", "CB", "100.1", "alpha", "m-same");
        affinities.save(&affinity_path).unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", true),
            ],
            affinity_path,
        )
        .unwrap();
        let envelope = json!({
            "type": "events_api",
            "envelope_id": "e-thread",
            "payload": {
                "team_id": "T1",
                "event": {
                    "type": "message",
                    "channel": "CB",
                    "thread_ts": "100.1",
                    "ts": "100.2",
                    "user": "U1",
                    "text": "continue"
                }
            }
        });

        assert_eq!(
            catalog
                .resolve_envelope(&envelope)
                .unwrap()
                .unwrap()
                .repo
                .id,
            "alpha"
        );
    }

    #[test]
    fn missing_team_id_and_external_slack_connect_team_fail_closed() {
        let tmp = tempdir().unwrap();
        let catalog = SlackCatalog::new(
            vec![
                repo(tmp.path(), "alpha", "T1", "CA", true),
                repo(tmp.path(), "beta", "T1", "CB", true),
            ],
            tmp.path().join("affinity.json"),
        )
        .unwrap();

        // Missing team_id with explicit repo:<id> must be dropped (fail closed).
        let missing_team = json!({
            "type": "slash_commands",
            "envelope_id": "e-missing",
            "payload": {
                "command": "/kranz",
                "text": "repo:alpha status",
                "channel_id": "CA",
                "response_url": "https://example.invalid/response"
            }
        });
        assert!(catalog.resolve_envelope(&missing_team).unwrap().is_none());

        // Modal private_metadata.teamId alone is NOT a trusted team source.
        let metadata_only = json!({
            "type": "interactive",
            "envelope_id": "e-modal",
            "payload": {
                "type": "view_submission",
                "view": {
                    "private_metadata": "{\"repoId\":\"alpha\",\"teamId\":\"T1\",\"channelId\":\"CA\"}"
                }
            }
        });
        assert!(catalog.resolve_envelope(&metadata_only).unwrap().is_none());

        // Enterprise Grid org-wide app: payload.team is null, payload.user.team_id is T1.
        let enterprise = json!({
            "type": "interactive",
            "envelope_id": "e-grid",
            "payload": {
                "type": "view_submission",
                "team": null,
                "user": { "id": "U1", "team_id": "T1" },
                "view": {
                    "private_metadata": "{\"repoId\":\"alpha\",\"channelId\":\"CA\"}"
                }
            }
        });
        assert_eq!(
            catalog
                .resolve_envelope(&enterprise)
                .unwrap()
                .unwrap()
                .repo
                .id,
            "alpha"
        );

        // Slack Connect message from an external team (event.user_team = T_EXT).
        let slack_connect = json!({
            "type": "events_api",
            "envelope_id": "e-connect",
            "payload": {
                "team_id": "T1",
                "event": {
                    "type": "message",
                    "channel": "CA",
                    "user": "U_EXT",
                    "user_team": "T_EXT",
                    "text": "hello"
                }
            }
        });
        assert!(catalog.resolve_envelope(&slack_connect).unwrap().is_none());
    }
}
