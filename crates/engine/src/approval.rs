//! Attribution of the original plan commit. An authenticated capability
//! identifies a route into the engine, never proof of a human at the keyboard.
use crate::error::{EngineError, Result};
use crate::live_permission::Actor;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalSource {
    Repository,
    Interactive,
    Api,
    Slack,
    Exec,
    Draft,
    DraftEnqueue,
    GithubAutoQueue,
}

impl ApprovalSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Repository => "repository",
            Self::Interactive => "interactive",
            Self::Api => "api",
            Self::Slack => "slack",
            Self::Exec => "exec",
            Self::Draft => "draft",
            Self::DraftEnqueue => "draft-enqueue",
            Self::GithubAutoQueue => "github-auto-queue",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanApproval {
    pub source: ApprovalSource,
    pub actor: Actor,
}

impl PlanApproval {
    pub(crate) fn from_actor(actor: Actor) -> Result<Self> {
        let source = match &actor {
            Actor::LocalRepositoryAuthority => ApprovalSource::Repository,
            Actor::LocalMutationCapability => ApprovalSource::Api,
            Actor::SlackUser(id) if valid_slack_approver(id) => ApprovalSource::Slack,
            Actor::SlackUser(_) => {
                return Err(EngineError::InvalidState("invalid Slack approver".into()))
            }
            Actor::Policy => {
                return Err(EngineError::InvalidState(
                    "policy is not plan consent".into(),
                ))
            }
        };
        Ok(Self { source, actor })
    }

    pub(crate) fn repository(source: ApprovalSource) -> Result<Self> {
        let approval = Self {
            source,
            actor: Actor::LocalRepositoryAuthority,
        };
        approval.validate()?;
        Ok(approval)
    }

    /// The pairs the constructors above can produce. Replay checks a
    /// recorded approval against the same rule, so a crafted line cannot
    /// attribute a plan to policy or to a route its actor never used.
    pub(crate) fn validate(&self) -> Result<()> {
        let valid = match (self.source, &self.actor) {
            (ApprovalSource::Slack, Actor::SlackUser(id)) => valid_slack_approver(id),
            (ApprovalSource::Api, Actor::LocalMutationCapability) => true,
            (ApprovalSource::Slack | ApprovalSource::Api, _) => false,
            (_, Actor::LocalRepositoryAuthority) => true,
            _ => false,
        };
        if valid {
            Ok(())
        } else {
            Err(EngineError::InvalidState(format!(
                "plan approval source {} does not match its {} actor",
                self.source.as_str(),
                self.actor_class()
            )))
        }
    }

    pub fn actor_class(&self) -> &'static str {
        match self.actor {
            Actor::LocalRepositoryAuthority => "local-repository-authority",
            Actor::LocalMutationCapability => "local-mutation-capability",
            Actor::SlackUser(_) => "slack-user",
            Actor::Policy => "policy",
        }
    }
}

fn valid_slack_approver(id: &str) -> bool {
    !id.trim().is_empty()
        && id.len() <= 256
        && !id
            .chars()
            .any(|c| c.is_control() || crate::presentation::ambiguous(c))
}

/// Seq of the approval the reducer applies. It only honours `plan.approved`
/// from `Planning`, which the first one ends, so a later one is a line
/// appended outside the approval path and changes nothing.
pub(crate) fn effective_seq(events: &[crate::events::Event], mission_id: &str) -> Option<u64> {
    events.iter().find_map(|event| {
        (event.mission_id == mission_id
            && matches!(event.kind, crate::events::EventKind::PlanApproved { .. }))
        .then_some(event.seq)
    })
}

/// Portable projection. Keep account identifiers out of derived reports,
/// and retain the sequence even for a legacy event with unknown attribution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRecord {
    pub seq: u64,
    pub source: Option<ApprovalSource>,
    pub actor_class: Option<String>,
}

impl ApprovalRecord {
    pub(crate) fn new(seq: u64, approval: Option<&PlanApproval>) -> Self {
        Self {
            seq,
            source: approval.map(|a| a.source),
            actor_class: approval.map(|a| a.actor_class().to_owned()),
        }
    }

    pub fn description(&self) -> String {
        format!(
            "{} ({})",
            self.source.map_or("unavailable", ApprovalSource::as_str),
            self.actor_class.as_deref().unwrap_or("actor unavailable")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        event_log::read_events_checked, events::EventKind, paths::MissionPaths,
        provenance::provenance_chain,
    };

    #[test]
    fn plan_approval_source_preserves_historical_hash_and_unknown_identity() {
        // Fixed v2 chain-only record from the pre-attribution contract.
        let line = r#"{"h":"8e882e04c8835a900119332638a7aca4e39c20d044c8e9655cef75fc2e5beb02","missionId":"m-legacy","payload":{"plan":{"goal":"old goal","milestones":[],"validationContract":[]}},"seq":1,"ts":"2026-11-02T10:22:34Z","type":"plan.approved","v":2}"#;
        let temp = tempfile::tempdir().unwrap();
        let paths = MissionPaths::new(temp.path(), "m-legacy");
        std::fs::create_dir_all(paths.mission_dir()).unwrap();
        std::fs::write(paths.events_file(), format!("{line}\n")).unwrap();
        let events = read_events_checked(&paths).unwrap();
        assert_eq!(events.len(), 1);
        assert!(matches!(
            events[0].kind,
            EventKind::PlanApproved { approval: None, .. }
        ));
        let projected = serde_json::to_value(&events[0]).unwrap();
        assert!(projected["payload"].get("approval").is_none());
        let chain = provenance_chain(&paths.mission_dir(), "m-legacy", &events).unwrap();
        let record = chain.decisions[0].approval.as_ref().unwrap();
        assert_eq!(record.source, None);
        assert_eq!(record.actor_class, None);
        assert_eq!(
            std::fs::read_to_string(paths.events_file()).unwrap(),
            format!("{line}\n")
        );
        std::fs::write(
            paths.events_file(),
            format!("{}\n", line.replace("old goal", "new goal")),
        )
        .unwrap();
        assert!(read_events_checked(&paths).is_err());
    }

    #[test]
    fn plan_approval_source_refuses_policy_and_invalid_slack_actors() {
        for actor in [
            Actor::Policy,
            Actor::SlackUser(" ".into()),
            Actor::SlackUser("U\n1".into()),
            Actor::SlackUser("x".repeat(257)),
        ] {
            assert!(PlanApproval::from_actor(actor).is_err());
        }
    }

    #[test]
    fn plan_approval_validate_refuses_pairs_no_constructor_produces() {
        let pair = |source, actor| PlanApproval { source, actor };
        for approval in [
            pair(ApprovalSource::Repository, Actor::Policy),
            pair(ApprovalSource::Slack, Actor::LocalRepositoryAuthority),
            pair(ApprovalSource::Api, Actor::SlackUser("U1".into())),
            pair(ApprovalSource::Exec, Actor::LocalMutationCapability),
            pair(ApprovalSource::Slack, Actor::SlackUser("U\u{202e}1".into())),
        ] {
            assert!(approval.validate().is_err(), "{approval:?}");
        }
        assert!(PlanApproval::repository(ApprovalSource::Slack).is_err());
        assert!(PlanApproval::repository(ApprovalSource::Api).is_err());
        for approval in [
            PlanApproval::repository(ApprovalSource::Exec).unwrap(),
            PlanApproval::from_actor(Actor::LocalMutationCapability).unwrap(),
            PlanApproval::from_actor(Actor::SlackUser("U1".into())).unwrap(),
        ] {
            approval.validate().unwrap();
        }
    }
}
