#!/bin/sh
# Stub-safe proof for the KRANZ_NATIVE_QUEUE=1 bridge. No live city, bead
# store, agent account, or mission is used: gc and kranz are deterministic
# stubs, while the production dispatch/worker/run-bead scripts run unchanged.
set -eu

BIN_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")/../bin" && pwd)
SANDBOX=$(mktemp -d "${TMPDIR:-/tmp}/kranz-native-queue.XXXXXX")
cleanup() {
    rm -rf "$SANDBOX"
}
trap cleanup EXIT INT TERM

CITY="$SANDBOX/city"
RIG_DIR="$SANDBOX/rig with spaces"
STUB_BIN="$SANDBOX/stubbin"
STATUS_FILE="$SANDBOX/bead.status"
GC_LOG="$SANDBOX/gc.log"
WORK_COUNT="$SANDBOX/work.count"
WORK_LOG="$SANDBOX/work.log"
EXEC_COUNT="$SANDBOX/exec.count"
FAIL_CLOSE_ONCE="$SANDBOX/fail-close-once"
HOSTILE_IDS="$SANDBOX/hostile-ids"
HOSTILE_JSON="$SANDBOX/hostile-json"
SHOW_COMMENTS_JSON="$SANDBOX/show-comments.json"
mkdir -p "$CITY/.gc" "$RIG_DIR" "$STUB_BIN"
git -C "$RIG_DIR" init -q
printf '%s\n' open > "$STATUS_FILE"
: > "$GC_LOG"
: > "$WORK_COUNT"
: > "$WORK_LOG"
printf '%s\n' 0 > "$EXEC_COUNT"
: > "$FAIL_CLOSE_ONCE"

fail() {
    echo "FAIL [$1]: expected $2, observed $3" >&2
    exit 1
}

cat > "$STUB_BIN/gc" <<'GC_STUB'
#!/bin/sh
set -u
if [ "${1:-}" = "--city" ]; then
    shift 2
fi
printf '%s\n' "$*" >> "$GC_LOG"

write_status() {
    printf '%s\n' "$1" > "$STATUS_FILE.tmp.$$"
    mv -f "$STATUS_FILE.tmp.$$" "$STATUS_FILE"
}

# Hostile-id mode: both id listings return the raw lines of $HOSTILE_IDS, or
# raw JSON array from $HOSTILE_JSON (to test embedded newlines inside .id).
if [ -e "$HOSTILE_JSON" ]; then
    case "${1:-} ${2:-}" in
        "bd list" | "bd ready")
            cat "$HOSTILE_JSON"
            exit 0
            ;;
    esac
fi
if [ -e "$HOSTILE_IDS" ]; then
    case "${1:-} ${2:-}" in
        "bd list" | "bd ready")
            jq -R -s 'split("\n") | map(select(length > 0)) | map({id:., labels:["kranz"], status:"in_progress", updated_at:"2020-01-01T00:00:00Z"})' < "$HOSTILE_IDS"
            exit 0
            ;;
    esac
fi

case "${1:-} ${2:-}" in
    "bd list")
        STATUS=$(cat "$STATUS_FILE")
        if [ "$STATUS" = "in_progress" ]; then
            jq -n '[{id:"rig-1",labels:["kranz"],status:"in_progress",updated_at:"2020-01-01T00:00:00Z"}]'
        else
            printf '%s\n' '[]'
        fi
        ;;
    "bd ready")
        if [ "$(cat "$STATUS_FILE")" = "open" ]; then
            printf '%s\n' '[{"id":"rig-1"}]'
        else
            printf '%s\n' '[]'
        fi
        ;;
    "bd show")
        SHOW_ID=${3:-}
        if [ "$SHOW_ID" = "uncertain" ]; then
            if [ ! -e "$STATUS_FILE.unknown" ]; then
                : > "$STATUS_FILE.unknown"
                exit 1
            fi
            printf '%s\n' '{"status":"in_progress"}'
        elif [ "$SHOW_ID" = "rig-1" ]; then
            STATUS=$(cat "$STATUS_FILE")
            COMMENTS='[]'
            if [ -e "$SHOW_COMMENTS_JSON" ]; then
                COMMENTS=$(cat "$SHOW_COMMENTS_JSON")
            fi
            jq -n --arg status "$STATUS" --argjson comments "$COMMENTS" '{id:"rig-1",title:"Gas City bead: victim",description:"exercise native dispatch",acceptance_criteria:"mission completes",labels:["kranz"],status:$status,external_ref:"",updated_at:"2020-01-01T00:00:00Z",comments:$comments}'
        else
            jq -n --arg id "$SHOW_ID" '{id:$id,title:"foreign",labels:[],status:"open",updated_at:"2020-01-01T00:00:00Z",comments:[]}'
        fi
        ;;
    "bd update")
        if [ "${3:-}" = "rig-1" ]; then
            case " $* " in
                *" --claim "*) write_status in_progress ;;
                *" --status open "*) write_status open ;;
                *" --status blocked "*) write_status blocked ;;
                *) : ;;
            esac
        fi
        ;;
    "bd close")
        [ "${3:-}" = "rig-1" ] || exit 1
        if [ -e "$FAIL_CLOSE_ONCE" ]; then
            rm -f "$FAIL_CLOSE_ONCE"
            exit 1
        fi
        write_status closed
        ;;
    "bd comment" | "event emit" | "mail send")
        ;;
    *)
        echo "unexpected gc invocation: $*" >&2
        exit 1
        ;;
esac
GC_STUB
chmod +x "$STUB_BIN/gc"

cat > "$STUB_BIN/kranz" <<'KRANZ_STUB'
#!/bin/sh
set -u
case ${1:-} in
    exec)
        shift
        MFILE=""
        SAW_ENQUEUE=0
        SOURCE=""
        EXTERNAL_REF=""
        while [ "$#" -gt 0 ]; do
            case $1 in
                -f | --file)
                    MFILE=$2
                    shift 2
                    ;;
                --enqueue)
                    SAW_ENQUEUE=1
                    shift
                    ;;
                --enqueue-source)
                    SOURCE=$2
                    shift 2
                    ;;
                --enqueue-external-ref)
                    EXTERNAL_REF=$2
                    shift 2
                    ;;
                --max-cycles)
                    shift 2
                    ;;
                *) shift ;;
            esac
        done
        [ "$SAW_ENQUEUE" -eq 1 ] || { echo "exec missing --enqueue" >&2; exit 1; }
        [ "$SOURCE" = "gascity" ] || { echo "exec missing gascity source" >&2; exit 1; }
        [ "$EXTERNAL_REF" = "rig-1" ] || { echo "exec missing rig-1 external ref" >&2; exit 1; }
        grep -q '^Gas City bead: rig-1$' "$MFILE" || {
            echo "mission brief missing Gas City bead marker" >&2
            exit 1
        }
        COUNT=$(cat "$EXEC_COUNT")
        COUNT=$((COUNT + 1))
        printf '%s\n' "$COUNT" > "$EXEC_COUNT"
        case $COUNT in
            1) MID=m-abc123 ;;
            2) MID=m-def456 ;;
            *) echo "unexpected exec count $COUNT" >&2; exit 1 ;;
        esac
        mkdir -p .kranz/queue ".kranz/missions/$MID"
        jq -n --arg missionId "$MID" --arg externalRef "$EXTERNAL_REF" --argjson createdUnixSecs "$(date +%s)" \
            '{schemaVersion:1,missionId:$missionId,producer:"gascity",externalRef:$externalRef,createdUnixSecs:$createdUnixSecs}' \
            > ".kranz/missions/$MID/enqueue-source.json"
        printf '{"missionId":"%s","priority":2,"seq":%s}\n' "$MID" "$((COUNT - 1))" > ".kranz/queue/002-0000000000000000000$((COUNT - 1))-$MID.json"
        jq -n --arg id "$MID" --arg goal "$(cat "$MFILE")" '{mission:{id:$id,goal:$goal,status:"approved"}}' > ".kranz/missions/$MID/state.json"
        echo "kranz exec $MID QUEUED cost=\$0.01 branch=kranz/mission-$MID seq=$((COUNT - 1))"
        ;;
    work)
        printf '%s\n' "$*" >> "$WORK_LOG"
        EXPECTED=""
        if [ "${2:-}" = "--once" ] && [ "${3:-}" = "--expect" ]; then
            EXPECTED=${4:-}
        fi
        ENTRY=$(find .kranz/queue -name '*.json' -type f | sort | head -1)
        [ -n "$ENTRY" ] || { echo "queue empty"; exit 0; }
        MID=$(jq -r '.missionId' < "$ENTRY")
        [ -z "$EXPECTED" ] || [ "$EXPECTED" = "$MID" ] || {
            echo "expected $EXPECTED, found $MID" >&2
            exit 1
        }
        COUNT=$(wc -l < "$WORK_COUNT" | tr -d ' ')
        printf '%s\n' work >> "$WORK_COUNT"
        jq '.mission.status = "complete"' ".kranz/missions/$MID/state.json" > ".kranz/missions/$MID/state.json.tmp"
        mv -f ".kranz/missions/$MID/state.json.tmp" ".kranz/missions/$MID/state.json"
        rm -f "$ENTRY"
        echo "running mission $MID from the queue"
        echo "ran: $MID (prior count $COUNT)"
        ;;
    queue)
        [ "${2:-}" = "--remove" ] || exit 1
        rm -f .kranz/queue/*-"${3:-}".json
        echo "removed ${3:-} from the queue"
        ;;
    config)
        # The dispatcher's scrutiny floor: this rig keeps scrutiny on.
        [ "${2:-}" = "show" ] || exit 1
        echo '{"skipScrutiny": false}'
        ;;
    abandon)
        MID=${2:-}
        jq '.mission.status = "abandoned"' ".kranz/missions/$MID/state.json" > ".kranz/missions/$MID/state.json.tmp"
        mv -f ".kranz/missions/$MID/state.json.tmp" ".kranz/missions/$MID/state.json"
        ;;
    *)
        echo "unexpected kranz invocation: $*" >&2
        exit 1
        ;;
esac
KRANZ_STUB
chmod +x "$STUB_BIN/kranz"

export GC_LOG STATUS_FILE WORK_COUNT WORK_LOG EXEC_COUNT FAIL_CLOSE_ONCE HOSTILE_IDS HOSTILE_JSON SHOW_COMMENTS_JSON RIG_DIR
export PATH="$STUB_BIN:$PATH"

DISPATCH_OUT=$(GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    "$BIN_DIR/kranz-dispatch" 2>&1)
case $DISPATCH_OUT in
    *"bead rig-1 -> native queue mission m-abc123"*) : ;;
    *) fail dispatch "a native queue handoff" "$DISPATCH_OUT" ;;
esac
[ -f "$RIG_DIR/.kranz/queue/002-00000000000000000000-m-abc123.json" ] ||
    fail enqueue "a native QueueEntry" "queue file absent"
[ "$(jq -r '.externalRef' < "$RIG_DIR/.kranz/missions/m-abc123/enqueue-source.json")" = "rig-1" ] ||
    fail source-binding "structured externalRef rig-1" "source receipt missing or wrong"
[ ! -d "$CITY/.gc/kranz-spool" ] ||
    fail no-spool "no private spool directory" "spool directory exists"
echo "NATIVE-DISPATCH: PASS (approved mission queued; no private spool)"

# An old City updated_at must not make reclaim cancel a perfectly healthy
# native entry that is merely waiting in the durable queue.
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 KRANZ_CLAIM_TTL=1 \
    "$BIN_DIR/kranz-dispatch" --reclaim >/dev/null 2>&1
[ "$(cat "$STATUS_FILE")" = "in_progress" ] ||
    fail queued-ttl "in_progress durable ownership" "$(cat "$STATUS_FILE")"
[ -f "$RIG_DIR/.kranz/queue/002-00000000000000000000-m-abc123.json" ] ||
    fail queued-ttl "queue entry preserved" "queue entry removed"
echo "NATIVE-RECLAIM: PASS (durable queue ownership survives City TTL)"

# A bead id is City data. One that is not a plain id (a glob, embedded
# whitespace that would split into options, a leading dash) must be skipped
# by both the reclaim sweep and the ready drain before any gc call names it.
printf '%s\n' '*' 'rig-1 --status open' '-rf' > "$HOSTILE_IDS"
LOG_MARK=$(($(wc -l < "$GC_LOG") + 1))
HOSTILE_OUT=$(cd "$RIG_DIR" && GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    KRANZ_CLAIM_TTL=1 "$BIN_DIR/kranz-dispatch" 2>&1) || true
rm -f "$HOSTILE_IDS"
HOSTILE_CALLS=$(tail -n "+$LOG_MARK" "$GC_LOG" | grep -vE '^bd (list|ready) ' || true)
[ -z "$HOSTILE_CALLS" ] ||
    fail hostile-ids "no gc call naming an invalid id" "$HOSTILE_CALLS"
[ "$(printf '%s\n' "$HOSTILE_OUT" | grep -c 'skipped invalid bead id')" -eq 6 ] ||
    fail hostile-ids "three skips in each of the sweep and the drain" "$HOSTILE_OUT"
[ "$(cat "$STATUS_FILE")" = "in_progress" ] ||
    fail hostile-ids "the real bead untouched" "$(cat "$STATUS_FILE")"
echo "NATIVE-HOSTILE-IDS: PASS (invalid bead ids skipped whole, never split or globbed)"

# A transient City outage must tell the supervisor to back off.
: > "$STATUS_FILE"
STATUS_CODE=0
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1 || STATUS_CODE=$?
[ "$STATUS_CODE" -eq 75 ] || fail unreadable-bead "retry status 75" "$STATUS_CODE"
[ ! -s "$WORK_COUNT" ] || fail unreadable-bead "no work" "$(cat "$WORK_COUNT")"
printf '%s\n' in_progress > "$STATUS_FILE"
echo "NATIVE-UNREADABLE: PASS (unconfirmed City state backs off)"

# The first City close fails after the mission completed. The runnable queue
# entry must still be consumed exactly once, while a return-only receipt keeps
# the missing City transition recoverable.
set +e
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
FIRST_CODE=$?
set -e
[ "$FIRST_CODE" -eq 75 ] || fail once-exit "exit 75 for unsettled City return" "$FIRST_CODE"
PENDING="$RIG_DIR/.kranz/missions/m-abc123/gascity-return-pending.json"
[ -f "$PENDING" ] || fail return-receipt "a pending City return receipt" "receipt absent"
[ "$(cat "$STATUS_FILE")" = "in_progress" ] ||
    fail first-close "in_progress after the injected close failure" "$(cat "$STATUS_FILE")"
[ "$(wc -l < "$WORK_COUNT" | tr -d ' ')" -eq 1 ] ||
    fail single-run "one kranz work invocation" "$(cat "$WORK_COUNT")"
grep -q '^work --once --expect m-abc123$' "$WORK_LOG" ||
    fail expected-front "work --once --expect m-abc123" "$(cat "$WORK_LOG")"

# The next worker pass drains the return receipt before looking for runnable
# work. It closes the bead and deletes the receipt without another work call.
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
[ "$(cat "$STATUS_FILE")" = "closed" ] ||
    fail return-retry closed "$(cat "$STATUS_FILE")"
[ ! -e "$PENDING" ] || fail return-retry "receipt removed" "receipt remains"
[ -f "$RIG_DIR/.kranz/missions/m-abc123/enqueue-source.returned.json" ] ||
    fail return-retry "archived producer receipt" "returned receipt absent"
[ "$(wc -l < "$WORK_COUNT" | tr -d ' ')" -eq 1 ] ||
    fail no-replay "still one kranz work invocation" "$(cat "$WORK_COUNT")"

echo "NATIVE-RETURN: PASS (failed City write retried without mission replay)"

# A normal sibling kranz dispatcher is allowed to consume the shared queue.
# The durable source receipt must still let the City worker discover and
# return that terminal result; queue presence is not the ownership record.
printf '%s\n' open > "$STATUS_FILE"
: > "$FAIL_CLOSE_ONCE"
DISPATCH_OUT=$(GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    "$BIN_DIR/kranz-dispatch" 2>&1)
case $DISPATCH_OUT in
    *"bead rig-1 -> native queue mission m-def456"*) : ;;
    *) fail sibling-dispatch "mission m-def456" "$DISPATCH_OUT" ;;
esac
( cd "$RIG_DIR" && kranz work --once >/dev/null )
[ ! -e "$RIG_DIR/.kranz/queue/002-00000000000000000001-m-def456.json" ] ||
    fail sibling-drain "queue entry consumed" "queue entry remains"
set +e
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
SIBLING_CODE=$?
set -e
[ "$SIBLING_CODE" -eq 75 ] || fail sibling-return "exit 75 after injected City failure" "$SIBLING_CODE"
[ -f "$RIG_DIR/.kranz/missions/m-def456/gascity-return-pending.json" ] ||
    fail sibling-return "pending return receipt" "receipt absent"
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
[ "$(cat "$STATUS_FILE")" = "closed" ] ||
    fail sibling-return closed "$(cat "$STATUS_FILE")"
[ -f "$RIG_DIR/.kranz/missions/m-def456/enqueue-source.returned.json" ] ||
    fail sibling-return "archived producer receipt" "returned receipt absent"
[ "$(wc -l < "$WORK_COUNT" | tr -d ' ')" -eq 2 ] ||
    fail sibling-no-replay "two total work invocations" "$(cat "$WORK_COUNT")"
echo "NATIVE-SIBLING: PASS (generic drain still returns to City without replay)"

# Planning may have held the City claim longer than its TTL before the source
# write. A fresh approved source without a queue file is still the live
# source-before-queue interval and must not be reclaimed using that older City
# timestamp.
printf '%s\n' in_progress > "$STATUS_FILE"
mkdir -p "$RIG_DIR/.kranz/missions/m-fff111"
jq -n --argjson createdUnixSecs "$(date +%s)" \
    '{schemaVersion:1,missionId:"m-fff111",producer:"gascity",externalRef:"rig-1",createdUnixSecs:$createdUnixSecs}' \
    > "$RIG_DIR/.kranz/missions/m-fff111/enqueue-source.json"
printf '%s\n' '{"mission":{"id":"m-fff111","status":"approved"}}' \
    > "$RIG_DIR/.kranz/missions/m-fff111/state.json"
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 KRANZ_CLAIM_TTL=120 \
    "$BIN_DIR/kranz-dispatch" --reclaim >/dev/null 2>&1
[ "$(cat "$STATUS_FILE")" = "in_progress" ] ||
    fail fresh-source "in_progress bead" "$(cat "$STATUS_FILE")"
[ -f "$RIG_DIR/.kranz/missions/m-fff111/enqueue-source.json" ] ||
    fail fresh-source "active source receipt" "source receipt was reclaimed"
rm -f "$RIG_DIR/.kranz/missions/m-fff111/enqueue-source.json" \
    "$RIG_DIR/.kranz/missions/m-fff111/state.json"
rmdir "$RIG_DIR/.kranz/missions/m-fff111"
echo "NATIVE-PREQUEUE: PASS (fresh source uses receipt-local TTL)"

# A crash after the source receipt but before queue visibility leaves an
# approved mission with no queue owner. It must age into normal reclaim,
# reopen the bead, and retire the orphaned binding rather than standing
# forever merely because the source file exists.
printf '%s\n' in_progress > "$STATUS_FILE"
mkdir -p "$RIG_DIR/.kranz/missions/m-eee999"
printf '%s\n' '{"schemaVersion":1,"missionId":"m-eee999","producer":"gascity","externalRef":"rig-1","createdUnixSecs":1}' \
    > "$RIG_DIR/.kranz/missions/m-eee999/enqueue-source.json"
printf '%s\n' '{"mission":{"id":"m-eee999","status":"approved"}}' \
    > "$RIG_DIR/.kranz/missions/m-eee999/state.json"
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 KRANZ_CLAIM_TTL=1 \
    "$BIN_DIR/kranz-dispatch" --reclaim >/dev/null 2>&1
[ "$(cat "$STATUS_FILE")" = "open" ] ||
    fail orphan-reclaim "open bead" "$(cat "$STATUS_FILE")"
[ -f "$RIG_DIR/.kranz/missions/m-eee999/enqueue-source.cancelled.json" ] ||
    fail orphan-reclaim "cancelled source receipt" "active receipt remains"
[ ! -e "$RIG_DIR/.kranz/missions/m-eee999/enqueue-source.json" ] ||
    fail orphan-reclaim "no active source receipt" "active receipt remains"
[ "$(jq -r '.mission.status' < "$RIG_DIR/.kranz/missions/m-eee999/state.json")" = "abandoned" ] ||
    fail orphan-reclaim "abandoned mission" "mission not abandoned"
echo "NATIVE-ORPHAN: PASS (pre-queue crash window reclaims after TTL)"

# A repository can commit files under .kranz/missions/. A receipt and state
# file that arrive that way are repository content, not a record of a mission
# this host ran, and must not close a bead. The same two files left untracked
# are a real terminal return and do.
if command -v git >/dev/null 2>&1; then
    HOSTILE="$SANDBOX/hostile"
    mkdir -p "$HOSTILE/.kranz/missions/m-bad001"
    git -C "$HOSTILE" init -q
    printf '%s\n' '{"schemaVersion":1,"missionId":"m-bad001","producer":"gascity","externalRef":"rig-1","createdUnixSecs":1}' \
        > "$HOSTILE/.kranz/missions/m-bad001/enqueue-source.json"
    printf '%s\n' '{"mission":{"id":"m-bad001","status":"complete"}}' \
        > "$HOSTILE/.kranz/missions/m-bad001/state.json"
    git -C "$HOSTILE" add -f .kranz/missions/m-bad001
    printf '%s\n' open > "$STATUS_FILE"
    rm -f "$FAIL_CLOSE_ONCE"
    set +e
    GC_CITY="$CITY" KRANZ_RIG_DIR="$HOSTILE" KRANZ_NATIVE_QUEUE=1 \
        "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
    set -e
    [ "$(cat "$STATUS_FILE")" = "open" ] ||
        fail tracked-receipt "bead left open" "$(cat "$STATUS_FILE")"
    [ -f "$HOSTILE/.kranz/missions/m-bad001/enqueue-source.json" ] ||
        fail tracked-receipt "tracked receipt untouched" "receipt was retired"

    git -C "$HOSTILE" rm -q --cached -r .kranz/missions/m-bad001
    set +e
    GC_CITY="$CITY" KRANZ_RIG_DIR="$HOSTILE" KRANZ_NATIVE_QUEUE=1 \
        "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
    set -e
    [ "$(cat "$STATUS_FILE")" = "closed" ] ||
        fail untracked-receipt "bead closed by a runtime receipt" "$(cat "$STATUS_FILE")"
    echo "NATIVE-TRACKED: PASS (a committed receipt closes nothing; a runtime one does)"

    # Case-variant tracked STATE.JSON must also be rejected (macOS icase bypass).
    HOSTILE_CASE="$SANDBOX/hostile-case"
    mkdir -p "$HOSTILE_CASE/.kranz/missions/m-bad002"
    git -C "$HOSTILE_CASE" init -q
    printf '%s\n' '{"schemaVersion":1,"missionId":"m-bad002","producer":"gascity","externalRef":"rig-1","createdUnixSecs":1}' \
        > "$HOSTILE_CASE/.kranz/missions/m-bad002/enqueue-source.json"
    printf '%s\n' '{"mission":{"id":"m-bad002","status":"complete"}}' \
        > "$HOSTILE_CASE/.kranz/missions/m-bad002/STATE.JSON"
    git -C "$HOSTILE_CASE" add -f .kranz/missions/m-bad002/STATE.JSON
    if [ ! -e "$HOSTILE_CASE/.kranz/missions/m-bad002/state.json" ]; then
        printf '%s\n' '{"mission":{"id":"m-bad002","status":"complete"}}' \
            > "$HOSTILE_CASE/.kranz/missions/m-bad002/state.json"
    fi
    printf '%s\n' open > "$STATUS_FILE"
    set +e
    GC_CITY="$CITY" KRANZ_RIG_DIR="$HOSTILE_CASE" KRANZ_NATIVE_QUEUE=1 \
        "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
    set -e
    [ "$(cat "$STATUS_FILE")" = "open" ] ||
        fail tracked-icase "bead left open when STATE.JSON is tracked" "$(cat "$STATUS_FILE")"
    git -C "$HOSTILE_CASE" rm -q --cached .kranz/missions/m-bad002/STATE.JSON
    set +e
    GC_CITY="$CITY" KRANZ_RIG_DIR="$HOSTILE_CASE" KRANZ_NATIVE_QUEUE=1 \
        "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
    set -e
    [ "$(cat "$STATUS_FILE")" = "closed" ] ||
        fail untracked-icase "bead closed once STATE.JSON is untracked" "$(cat "$STATUS_FILE")"
    echo "NATIVE-TRACKED-ICASE: PASS (case-variant tracked STATE.JSON is refused)"

    # A tracked queue entry must not spoof durable queue ownership during reclaim.
    HOSTILE_QUEUE="$SANDBOX/hostile-queue"
    mkdir -p "$HOSTILE_QUEUE/.kranz/missions/m-bad003" "$HOSTILE_QUEUE/.kranz/queue"
    git -C "$HOSTILE_QUEUE" init -q
    printf '%s\n' '{"schemaVersion":1,"missionId":"m-bad003","producer":"gascity","externalRef":"rig-1","createdUnixSecs":1}' \
        > "$HOSTILE_QUEUE/.kranz/missions/m-bad003/enqueue-source.json"
    printf '%s\n' '{"mission":{"id":"m-bad003","status":"approved"}}' \
        > "$HOSTILE_QUEUE/.kranz/missions/m-bad003/state.json"
    printf '%s\n' '{"missionId":"m-bad003","priority":2,"seq":0}' \
        > "$HOSTILE_QUEUE/.kranz/queue/002-00000000000000000000-m-bad003.json"
    git -C "$HOSTILE_QUEUE" add -f .kranz/queue/002-00000000000000000000-m-bad003.json
    printf '%s\n' in_progress > "$STATUS_FILE"
    GC_CITY="$CITY" KRANZ_RIG_DIR="$HOSTILE_QUEUE" KRANZ_NATIVE_QUEUE=1 KRANZ_CLAIM_TTL=1 \
        "$BIN_DIR/kranz-dispatch" --reclaim >/dev/null 2>&1
    [ "$(cat "$STATUS_FILE")" = "open" ] ||
        fail tracked-queue "expired binding reclaimed despite tracked queue file" "$(cat "$STATUS_FILE")"
    echo "NATIVE-TRACKED-QUEUE: PASS (tracked queue file does not spoof durable ownership)"

    # Fatal git errors (broken .git dir or corrupt index) must fail closed.
    BROKEN_GIT="$SANDBOX/broken-git"
    mkdir -p "$BROKEN_GIT/.git" "$BROKEN_GIT/.kranz/missions/m-bad004"
    printf '%s\n' '{"schemaVersion":1,"missionId":"m-bad004","producer":"gascity","externalRef":"rig-1","createdUnixSecs":1}' \
        > "$BROKEN_GIT/.kranz/missions/m-bad004/enqueue-source.json"
    printf '%s\n' '{"mission":{"id":"m-bad004","status":"complete"}}' \
        > "$BROKEN_GIT/.kranz/missions/m-bad004/state.json"
    printf '%s\n' open > "$STATUS_FILE"
    set +e
    GC_CITY="$CITY" KRANZ_RIG_DIR="$BROKEN_GIT" KRANZ_NATIVE_QUEUE=1 \
        "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
    set -e
    [ "$(cat "$STATUS_FILE")" = "open" ] ||
        fail git-error-fail-closed "bead left open on fatal git error" "$(cat "$STATUS_FILE")"
    [ -f "$BROKEN_GIT/.kranz/missions/m-bad004/enqueue-source.json" ] ||
        fail git-error-fail-closed "receipt untouched on fatal git error" "receipt was retired"
    echo "NATIVE-GIT-FAIL-CLOSED: PASS (fatal git error fails closed)"
else
    echo "NATIVE-TRACKED: SKIP (git not available)"
fi

# Multiline bead ids in bd JSON must be filtered inside jq so a hostile id
# with an embedded newline cannot inject another bead id line into dispatch.
printf '%s\n' '[{"id":"evil\nrig-1","labels":["kranz"],"status":"in_progress","updated_at":"2020-01-01T00:00:00Z"}]' > "$HOSTILE_JSON"
printf '%s\n' in_progress > "$STATUS_FILE"
LOG_MARK=$(($(wc -l < "$GC_LOG") + 1))
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_NATIVE_QUEUE=1 KRANZ_CLAIM_TTL=1 \
    "$BIN_DIR/kranz-dispatch" >/dev/null 2>&1 || true
rm -f "$HOSTILE_JSON"
ML_CALLS=$(tail -n "+$LOG_MARK" "$GC_LOG" | grep -vE '^bd (list|ready) ' || true)
[ -z "$ML_CALLS" ] ||
    fail multiline-json-id "no gc call for newline-injected bead id" "$ML_CALLS"
[ "$(cat "$STATUS_FILE")" = "in_progress" ] ||
    fail multiline-json-id "real bead untouched" "$(cat "$STATUS_FILE")"

# Multiline bead/mission ids and jq metacharacters in ids must be rejected by
# kranz-run-bead (single-line POSIX case checks, never line-by-line grep).
NL_BEAD=$(printf 'rig-1\nevil')
NL_MID=$(printf 'm-abc123\nevil')
JQ_MID='m-abc123") | error("pwn")'
for BAD_CASE in "bead:$NL_BEAD:m-abc123" "mid:rig-1:$NL_MID" "jqmid:rig-1:$JQ_MID"; do
    TAG=${BAD_CASE%%:*}
    REST=${BAD_CASE#*:}
    B_ID=${REST%%:*}
    M_ID=${REST#*:}
    LOG_MARK=$(($(wc -l < "$GC_LOG") + 1))
    BAD_CODE=0
    "$BIN_DIR/kranz-run-bead" --return-only "$CITY" "$B_ID" "$RIG_DIR" "$M_ID" >/dev/null 2>&1 || BAD_CODE=$?
    [ "$BAD_CODE" -eq 75 ] || fail "run-bead-$TAG" "exit 75 refusal" "$BAD_CODE"
    BAD_CALLS=$(tail -n "+$LOG_MARK" "$GC_LOG" || true)
    [ -z "$BAD_CALLS" ] || fail "run-bead-$TAG" "no gc calls after id refusal" "$BAD_CALLS"
done

# Return comment dedupe must safely handle jq metacharacters and null comment
# text via jq --arg without interpolating $MISSION_ID into jq syntax.
mkdir -p "$RIG_DIR/.kranz/missions/m-777777"
printf '%s\n' '{"schemaVersion":1,"missionId":"m-777777","producer":"gascity","externalRef":"rig-1","createdUnixSecs":1}' \
    > "$RIG_DIR/.kranz/missions/m-777777/enqueue-source.json"
printf '%s\n' '{"mission":{"id":"m-777777","status":"complete"}}' \
    > "$RIG_DIR/.kranz/missions/m-777777/state.json"
printf '%s\n' '[{"text":null},{"text":"tricky \"quote\" \\ $(id)"},{"text":"already posted m-777777"}]' > "$SHOW_COMMENTS_JSON"
printf '%s\n' in_progress > "$STATUS_FILE"
LOG_MARK=$(($(wc -l < "$GC_LOG") + 1))
"$BIN_DIR/kranz-run-bead" --return-only "$CITY" "rig-1" "$RIG_DIR" "m-777777" >/dev/null 2>&1
rm -f "$SHOW_COMMENTS_JSON"
[ "$(cat "$STATUS_FILE")" = "closed" ] ||
    fail jq-dedupe "bead closed" "$(cat "$STATUS_FILE")"
DUP_COMMENTS=$(tail -n "+$LOG_MARK" "$GC_LOG" | grep -c '^bd comment ' || true)
[ "$DUP_COMMENTS" -eq 0 ] ||
    fail jq-dedupe "zero duplicate comments posted" "$DUP_COMMENTS"
echo "NATIVE-ID-AND-JQ: PASS (multiline ids and jq metacharacters safely handled)"

# The rollback worker renames the receipt as well as the brief. Reconcile
# that actual receipt only after a confirmed terminal City transition.
SPOOL="$SANDBOX/spool"
mkdir "$SPOOL"
printf '%s\n' '{"id":"rig-1"}' > "$SPOOL/entry.json.deferred"
: > "$SPOOL/entry.deferred"
printf '%s\n' in_progress > "$STATUS_FILE"
GC_CITY="$CITY" KRANZ_NATIVE_QUEUE=0 KRANZ_SPOOL="$SPOOL" \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
[ -f "$SPOOL/entry.json.deferred" ] || fail deferred "preserved receipt" "missing"
printf '%s\n' closed > "$STATUS_FILE"
GC_CITY="$CITY" KRANZ_NATIVE_QUEUE=0 KRANZ_SPOOL="$SPOOL" \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
[ ! -e "$SPOOL/entry.deferred" ] && [ ! -e "$SPOOL/entry.json.deferred" ] ||
    fail deferred "swept terminal entry" "receipt remains"
echo "WORKER-DEFERRED: PASS (terminal receipt reconciled)"

# Sweeping a terminal entry must not take a dotted child bead's entry that
# was spooled in the same second: 100-rig-1.* also matches 100-rig-1.2.json.
# The child record has no rigDir, so the drain leaves it in place.
printf '%s\n' '{"id":"rig-1"}' > "$SPOOL/100-rig-1.json.deferred"
: > "$SPOOL/100-rig-1.md.deferred"
: > "$SPOOL/100-rig-1.events.log.deferred"
: > "$SPOOL/100-rig-1.deferred"
printf '%s\n' '{"id":"rig-1.2"}' > "$SPOOL/100-rig-1.2.json"
: > "$SPOOL/100-rig-1.2.md"
GC_CITY="$CITY" KRANZ_NATIVE_QUEUE=0 KRANZ_SPOOL="$SPOOL" \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1
[ ! -e "$SPOOL/100-rig-1.deferred" ] && [ ! -e "$SPOOL/100-rig-1.json.deferred" ] &&
    [ ! -e "$SPOOL/100-rig-1.md.deferred" ] && [ ! -e "$SPOOL/100-rig-1.events.log.deferred" ] ||
    fail dotted-child "the parent entry swept whole" "$(ls "$SPOOL")"
[ -f "$SPOOL/100-rig-1.2.json" ] && [ -f "$SPOOL/100-rig-1.2.md" ] ||
    fail dotted-child "the child bead's entry kept" "$(ls "$SPOOL")"
rm -f "$SPOOL/100-rig-1.2.json" "$SPOOL/100-rig-1.2.md"
echo "WORKER-DOTTED-CHILD: PASS (a sweep removes only its own entry's files)"

# Legacy spool recovery and drain must refuse invalid or multiline bead ids
# before calling bd show or kranz-run-bead.
printf '%s\n' '{"id":"rig-1\nevil","rigDir":"test"}' > "$SPOOL/bad-ml.json"
printf '%s\n' '{"id":"-rf","rigDir":"test"}' > "$SPOOL/bad-dash.json"
: > "$SPOOL/bad-dash.inflight"
LOG_MARK=$(($(wc -l < "$GC_LOG") + 1))
GC_CITY="$CITY" KRANZ_NATIVE_QUEUE=0 KRANZ_SPOOL="$SPOOL" \
    "$BIN_DIR/kranz-city-worker" --once >/dev/null 2>&1 || true
BAD_SPOOL_CALLS=$(tail -n "+$LOG_MARK" "$GC_LOG" || true)
[ -z "$BAD_SPOOL_CALLS" ] ||
    fail legacy-spool-bad-id "no gc calls for invalid legacy spool ids" "$BAD_SPOOL_CALLS"
[ -f "$SPOOL/bad-ml.json" ] && [ -f "$SPOOL/bad-dash.json" ] && [ -f "$SPOOL/bad-dash.inflight" ] ||
    fail legacy-spool-bad-id "invalid legacy spool entries left in place" "$(ls "$SPOOL")"
rm -f "$SPOOL/bad-ml.json" "$SPOOL/bad-dash.json" "$SPOOL/bad-dash.inflight"
echo "WORKER-LEGACY-BAD-ID: PASS (invalid and multiline legacy spool ids refused)"

# An unknown recovery lookup must leave its receipt quarantined even if
# the next lookup would succeed. A healthy neighbor can still be drained.
LEGACY_BIN="$SANDBOX/legacy-bin"
mkdir "$LEGACY_BIN"
cp "$BIN_DIR/kranz-city-worker" "$LEGACY_BIN/"
cat > "$LEGACY_BIN/kranz-run-bead" <<'RUN_STUB'
#!/bin/sh
printf '%s\n' "$2" >> "$STATUS_FILE.calls"
if [ "${FAIL_DEFER:-}" = "" ]; then
    printf '%s\n' closed > "$STATUS_FILE"
fi
RUN_STUB
cat > "$LEGACY_BIN/mv" <<'MV_STUB'
#!/bin/sh
if [ "$1" = "$KRANZ_SPOOL/b.json" ] && [ "${FAIL_DEFER:-}" = 1 ]; then
    exit 1
fi
exec /bin/mv "$@"
MV_STUB
chmod +x "$LEGACY_BIN/kranz-run-bead" "$LEGACY_BIN/mv"
rollback_worker() {
    GC_CITY="$CITY" KRANZ_NATIVE_QUEUE=0 KRANZ_SPOOL="$SPOOL" PATH="$LEGACY_BIN:$PATH" \
        "$LEGACY_BIN/kranz-city-worker" --once
}
printf '%s\n' '{"id":"uncertain","rigDir":"test"}' > "$SPOOL/a.json"
: > "$SPOOL/a.inflight"
printf '%s\n' '{"id":"rig-1","rigDir":"test"}' > "$SPOOL/b.json"
printf '%s\n' in_progress > "$STATUS_FILE"
rollback_worker
[ -f "$SPOOL/a.inflight" ] && [ -f "$SPOOL/a.json" ] && [ -f "$STATUS_FILE.unknown" ] &&
    [ ! -e "$SPOOL/b.json" ] && [ "$(cat "$STATUS_FILE.calls")" = "rig-1" ] ||
    fail recovery "only the healthy neighbor drained" "$(cat "$STATUS_FILE.calls")"
echo "WORKER-RECOVERY: PASS (unknown receipt skipped, neighbor drained)"

# Failed receipt renames must remain quarantined across restart, even
# when the brief already moved and City still reports in_progress.
printf '%s\n' '{"id":"rig-1","rigDir":"test"}' > "$SPOOL/b.json"
: > "$SPOOL/b.md"
: > "$STATUS_FILE.calls"
printf '%s\n' in_progress > "$STATUS_FILE"
CODE=0
FAIL_DEFER=1 rollback_worker || CODE=$?
[ "$CODE" -eq 75 ] && [ -f "$SPOOL/b.md.deferred" ] && [ -f "$SPOOL/b.json" ] &&
    [ -f "$SPOOL/b.inflight" ] && [ -f "$SPOOL/b.deferred" ] ||
    fail defer-rename "temporary error and preserved markers" "$CODE"
rollback_worker
[ -f "$SPOOL/b.json" ] && [ "$(cat "$STATUS_FILE.calls")" = "rig-1" ] ||
    fail defer-restart "one run and preserved receipt" "$(cat "$STATUS_FILE.calls")"
printf '%s\n' closed > "$STATUS_FILE"
rollback_worker
[ ! -e "$SPOOL/b.json" ] && [ ! -e "$SPOOL/b.md.deferred" ] && [ ! -e "$SPOOL/b.inflight" ] ||
    fail defer-recovery "swept partial deferral" "receipt remains"
echo "WORKER-RENAME: PASS (partial deferral survives a restart without replay)"

# Signal real idle workers with bounded waits. Starting them through an
# asynchronous shell list would cause SIGINT to be inherited as ignored.
cat > "$STUB_BIN/sleep" <<'SLEEP_STUB'
#!/bin/sh
: > "$IDLE_MARKER"
exec /bin/sleep "$@"
SLEEP_STUB
chmod +x "$STUB_BIN/sleep"
GC_CITY="$CITY" KRANZ_RIG_DIR="$RIG_DIR" KRANZ_SPOOL="$SPOOL" \
    python3 - "$BIN_DIR/kranz-city-worker" <<'PY'
import fcntl
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

spool = Path(os.environ["KRANZ_SPOOL"])
idle = spool / ".idle"
native_lock = Path(os.environ["GC_CITY"]) / ".gc/.kranz-worker-lock"
# Hold the acquisition guard at the exact point a second stale-lock
# contender would otherwise inspect and remove the first one's holder.
stale = spool / ".worker-lock"
stale.mkdir()
holder = stale / "holder"
holder.write_text("999999999 dead-holder\n")
env = dict(os.environ, KRANZ_NATIVE_QUEUE="0", IDLE_MARKER=str(idle))
with (spool / ".worker-lock.acquire").open("a") as guard:
    fcntl.flock(guard, fcntl.LOCK_EX)
    subprocess.run([sys.argv[1], "--once"], env=env, check=True, timeout=5)
    if not holder.exists():
        raise RuntimeError("second contender entered stale-lock recovery")
subprocess.run([sys.argv[1], "--once"], env=env, check=True, timeout=5)
if stale.exists():
    raise RuntimeError("stale lock was not reclaimed after guard release")
print("WORKER-CONTENTION: PASS (stale takeover serialized)")

for native, sig, replaced in [(0, signal.SIGINT, False), (1, signal.SIGTERM, False), (1, signal.SIGTERM, True)]:
    lock = native_lock if native else spool / ".worker-lock"
    env = dict(os.environ, KRANZ_NATIVE_QUEUE=str(native), IDLE_MARKER=str(idle))
    worker = subprocess.Popen([sys.argv[1]], env=env)
    try:
        deadline = time.monotonic() + 5
        while not idle.exists():
            if worker.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError("worker did not reach idle wait")
            time.sleep(0.02)
        idle.unlink()
        holder = lock / "holder"
        if not holder.read_text().startswith(f"{worker.pid} "):
            raise RuntimeError("worker did not own its lock")
        if replaced:
            holder.write_text("123 replacement\n")
        worker.send_signal(sig)
        if worker.wait(timeout=5) != 128 + sig:
            raise RuntimeError("unexpected worker shutdown status")
        if replaced:
            if holder.read_text().strip() != "123 replacement":
                raise RuntimeError("replacement holder changed")
        elif lock.exists():
            raise RuntimeError("lock remained after worker exit")
    finally:
        if worker.poll() is None:
            worker.kill()
            worker.wait()
PY
echo "WORKER-SHUTDOWN: PASS (idle loops exit and only release their own lock)"
echo "KRANZ-NATIVE-QUEUE: PASS"
