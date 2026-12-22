#!/bin/sh
# Work on Massif beside other sessions: each task in its own worktree, landed
# on main only as a fast-forward of a clean main checkout (see CLAUDE.md).
#
#   tools/task.sh start <name>   a worktree .worktrees/<name> on a new branch from main
#   tools/task.sh land           from a task's worktree: rebase on main, check the version
#                                and the notes, lint and test (on GitHub, but for the
#                                tests of tools/mac-tests.txt, built there and run here),
#                                fast-forward main, push it, remove the worktree. Several
#                                branches are checked at once; only the last step waits its
#                                turn. --local checks everything here, one land at a time,
#                                as it does by itself when GitHub cannot be reached
#   tools/task.sh land <name>... several finished branches together, with one run of the
#                                checks, from anywhere
#   tools/task.sh install        build the app of main and install it, from a copy of main;
#                                one session at a time; nothing to build when main is
#                                installed already (--force builds it again)
#   tools/task.sh preview [<branch>...]
#                                Massif Preview, an app beside Massif with settings of its
#                                own, to look at one branch or several together before any
#                                check: built by GitHub, or here with --local. Without a
#                                name, this worktree as it is, uncommitted edits included
#   tools/task.sh notes          move the notes waiting in .github/notes into the top
#                                section of .github/RELEASE_NOTES.md (before a release)
#   tools/task.sh cargo <args>   run cargo when one of the machine's build slots is free
#                                (MASSIF_BUILD_SLOTS, default 2): every build and test
#                                goes through it, so sessions take turns on the CPU
#   tools/task.sh status         the worktrees, and whether the main checkout is clean
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_INCREMENTAL=0

here=$(git rev-parse --show-toplevel)
# The main checkout is the first worktree git lists.
main=$(git -C "$here" worktree list --porcelain | sed -n '1s/^worktree //p')
# What every worktree shares: where installs take turns and say what they
# installed.
common=$(git -C "$main" rev-parse --path-format=absolute --git-common-dir)
lock="$common/massif-install.lock"
land_lock="$common/massif-land.lock"
held=""
build=""

# On a failure, say so plainly: nothing past the failed step was done. An
# install lets go of its turn and of its build, whatever happened.
args="$*"
finish() {
    code=$?
    [ -z "$build" ] || rm -rf "$build"
    [ -z "$held" ] || rm -rf "$held"
    [ -z "${land_turn:-}" ] || rm -rf "$land_turn"  # the land or install turn, held beside a build slot
    [ "$code" -eq 0 ] || stop_checks
    drop_batch
    git -C "$main" for-each-ref --format='delete %(refname)' "refs/landing/$$" | git -C "$main" update-ref --stdin
    [ "$code" -eq 0 ] || echo "tools/task.sh $args: stopped (exit $code). Main moves only once it says \"Landed\"; fix the cause, commit, run it again." >&2
}
trap finish EXIT
trap 'exit 130' INT TERM HUP

clean() { [ -z "$(git -C "$1" status --porcelain --untracked-files=no)" ]; }

# Build caches on an external disk when it is plugged in: each worktree's
# target/ is then a link to a folder of its own there, and the Mac's small
# disk keeps only the sources. MASSIF_BUILD_DISK names the disk (default the
# user's SSD); without it, or with under 10 GB free on it, target/ stays in
# the worktree. Installs always build on the Mac: signing an app bundle on
# exFAT fails on the "._" files macOS writes there.
build_disk=${MASSIF_BUILD_DISK:-"/Volumes/T7 Shield"}
builds="$build_disk/massif-build"
place_target() {
    [ -d "$build_disk" ] && [ -w "$build_disk" ] || return 0
    [ "$(df -g "$build_disk" 2>/dev/null | awk 'NR == 2 { print $4 }')" -ge 10 ] || return 0
    mkdir -p "$builds/$2" && ln -sfn "$builds/$2" "$1/target" && echo "Builds of $2 go to $builds/$2."
}
# The build folder a worktree's target/ links to, removed with it.
drop_target() {
    if [ -L "$1/target" ]; then
        dest=$(readlink "$1/target")
        case "$dest" in "$builds"/*) rm -rf "$dest" ;; esac
    fi
}
free_gb() { df -g /System/Volumes/Data 2>/dev/null | awk 'NR == 2 { print $4 }'; }

# One install at a time, and one land at a time: two installs would build
# side by side and the first done would clean away the other's build; lands
# side by side each run every test and choke the machine, and all but one
# fail to fast-forward anyway. A turn left by a run that is no longer going
# (stopped, crashed) is taken over. take_turn <lock> <what is happening>.
take_turn() {
    said=""
    while ! mkdir "$1" 2>/dev/null; do
        owner=$(cat "$1/pid" 2>/dev/null || true)
        if [ -n "$owner" ] && ! ps -p "$owner" -o command= 2>/dev/null | grep -q "task.sh"; then
            rm -rf "$1"
            continue
        fi
        # Taken a moment ago and not yet signed, or never signed: left over
        # after a minute.
        if [ -z "$owner" ] && [ -n "$(find "$1" -maxdepth 0 -mmin +1 2>/dev/null)" ]; then
            rm -rf "$1"
            continue
        fi
        if [ -z "$said" ]; then
            echo "Another session is $2 (process ${owner:-?}): waiting for it to finish."
            said=1
        fi
        sleep 5
    done
    held="$1"
    echo $$ > "$1/pid"
}

# The machine runs at most MASSIF_BUILD_SLOTS builds at once, every session
# and land together: more side by side only slows each one and the user's
# desktop. A build waits for a free slot. take_slot <what is happening>.
slots=${MASSIF_BUILD_SLOTS:-2}
take_slot() {
    said=""
    while :; do
        i=1
        while [ "$i" -le "$slots" ]; do
            slot="$common/massif-build-slot-$i.lock"
            if mkdir "$slot" 2>/dev/null; then
                held="$slot"
                echo $$ > "$slot/pid"
                return 0
            fi
            owner=$(cat "$slot/pid" 2>/dev/null || true)
            if { [ -n "$owner" ] && ! ps -p "$owner" -o command= 2>/dev/null | grep -q "task.sh"; } || { [ -z "$owner" ] && [ -n "$(find "$slot" -maxdepth 0 -mmin +1 2>/dev/null)" ]; }; then
                rm -rf "$slot"
                continue
            fi
            i=$((i + 1))
        done
        if [ -z "$said" ]; then
            echo "All $slots build slots are busy: waiting for one to free up before $1."
            said=1
        fi
        sleep 5
    done
}

# --- Landing ---------------------------------------------------------------

# Let go of the build slot, or of the land turn, before the end of the script.
free_slot() { [ -z "$held" ] || rm -rf "$held"; held=""; }
free_land() { [ -z "$land_turn" ] || rm -rf "$land_turn"; land_turn=""; }
take_land() { take_turn "$land_lock" "landing on main"; land_turn="$held"; held=""; }
land_turn=""

# The version is the next release: not one already tagged, and the same as the
# top of the release notes. A beta of it (vX.Y.Z-beta.N) does not make it out:
# only the exact tag vX.Y.Z does.
check_version() {
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$1/Cargo.toml" | head -1)
    notes=$(sed -n 's/^## New in \(.*\)/\1/p' "$1/.github/RELEASE_NOTES.md" | head -1)
    if git -C "$1" rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
        echo "v$version is already published: bump Cargo.toml to the next version and open '## New in <next>' in .github/RELEASE_NOTES.md." >&2
        exit 1
    fi
    if [ "$version" != "$notes" ]; then
        echo "Cargo.toml says $version but the release notes start with '## New in $notes'." >&2
        exit 1
    fi
}

# Whether two commits differ only in texts and pictures that no crate and no
# test reads. The three pages of docs/ that a test compares with the code, and
# the app's own help (under crates/), are not among them.
only_docs() {
    changed=$(git -C "$main" diff --name-only --no-renames "$1" "$2") || return 1
    printf '%s\n' "$changed" | while IFS= read -r f; do
        case "$f" in
        docs/terrain-nodes.md | docs/massifscript-reference.md | docs/terrain-graph.schema.json) echo no ;;
        "" | README.md | CLAUDE.md | .github/RELEASE_NOTES.md | .github/notes/*.md | docs/*.md | docs/images/* | docs/assets/* | site/*) ;;
        *) echo no ;;
        esac
    done | grep -q no && return 1
    return 0
}

# GitHub's side of the checks: .github/workflows/checks.yml, on a branch
# ci/<name> of its own.
repo=$(git -C "$main" remote get-url origin 2>/dev/null | sed -n 's#^.*github\.com[:/]\(.*\)$#\1#p' | sed 's/\.git$//')
repo=${MASSIF_REPO:-$repo}
poll=${MASSIF_POLL:-20}
run=""     # the run that checks this land
pushed=""  # its branch on GitHub
github_there() { [ -n "$repo" ] && command -v gh >/dev/null && gh api "repos/$repo" --jq .id >/dev/null 2>&1; }
stop_checks() {
    [ -z "$run" ] || gh run cancel "$run" -R "$repo" >/dev/null 2>&1 || true
    drop_pushed
}
drop_pushed() {
    [ -z "$pushed" ] || git -C "$main" push -q origin --delete "$pushed" >/dev/null 2>&1 || true
    pushed="" run=""
}
# Wait for the checks of a commit: 0 once every one passed, 1 when one failed,
# 2 when GitHub gives no answer. A job that waits for another is not listed
# before that one ends: only the end of the whole run says that all is done.
wait_checks() {
    waited=0 silent=0 said=""
    while :; do
        [ -n "$run" ] || run=$(gh api "repos/$repo/actions/workflows/checks.yml/runs?head_sha=$1&event=push&per_page=5" --jq "[.workflow_runs[] | select(.created_at >= \"$since\")][0].id // empty" 2>/dev/null) || run=""
        state=""
        [ -z "$run" ] || state=$(gh api "repos/$repo/actions/runs/$run/jobs?per_page=100" --jq '[.jobs[] | select(.name | startswith("check "))] | if any(.status == "completed" and .conclusion != "success") then "failed" elif any(.name | startswith("check tests")) and all(.status == "completed") then "all" else "\(map(select(.status == "completed")) | length) of \(length) checks passed" end' 2>/dev/null) || state=""
        if [ "$state" = all ]; then state=$(gh api "repos/$repo/actions/runs/$run" --jq 'if .status == "completed" and .conclusion == "success" then "passed" else "ending" end' 2>/dev/null) || state=""; fi
        case "$state" in
        passed) echo "GitHub's checks passed."; return 0 ;;
        failed)
            echo "A check failed on GitHub (https://github.com/$repo/actions/runs/$run):" >&2
            gh api "repos/$repo/actions/runs/$run/jobs?per_page=100" --jq '.jobs[] | select((.name | startswith("check ")) and .status == "completed" and .conclusion != "success") | "\(.id) \(.name): \(.conclusion)"' 2>/dev/null | while read -r job name; do
                echo "--- $name" >&2
                gh api "repos/$repo/actions/jobs/$job/logs" 2>/dev/null | sed 's/^[0-9TZ:.-]* //' | grep -E -A12 'panicked at|^error|^failures:|FAILED|test result: F' | tail -60 >&2 || true
            done
            return 1
            ;;
        "") # Out of answers for this hour (the API's limit, shared by every
            # session) is no silence: they come back.
            if [ "$(gh api rate_limit --jq .resources.core.remaining 2>/dev/null)" = 0 ]; then
                [ "$said" = limit ] || { echo "GitHub gives no more answers for now (its hourly limit): waiting."; said=limit; }
            else
                silent=$((silent + poll))
            fi
            ;;
        *) silent=0; [ "$state" = "$said" ] || { echo "GitHub: $state."; said=$state; } ;;
        esac
        waited=$((waited + poll))
        # No answer for ten minutes, or three hours in all (every machine
        # taken): the checks go on here.
        if [ "$silent" -ge 600 ] || [ "$waited" -ge 10800 ]; then return 2; fi
        sleep "$poll"
    done
}

# Every check of a commit checked out in a folder: check <folder> <commit> <name>.
check() {
    if [ "$way" = github ] && github_there; then
        if send "$2" "$3"; then
            echo "GitHub checks $3."
            # The Mac's tests as soon as GitHub has built them, the others
            # going on meanwhile. Without them, GitHub says why, or is silent.
            answer=2
            if fetch_built "$2" "$1/target/mac-tests" checks.yml "build-mac-$2" "check build-mac"; then
                take_slot "the tests that need this Mac"
                (cd "$1" && sh tools/checks.sh mac target/mac-tests)
                free_slot
                rm -rf "$1/target/mac-tests" "$1/target/mac-tests.zip"
                answer=0
            fi
            wait_checks "$2" || { [ $? -ne 1 ] || exit 1; answer=2; }
            [ "$answer" -ne 0 ] || return 0
            echo "No answer from GitHub: everything is checked here."
            stop_checks
            take_slot "landing"
            (cd "$1" && sh tools/checks.sh all)
            free_slot
            return 0
        fi
    fi
    [ "$way" = local ] || echo "GitHub cannot be reached: everything is checked here."
    take_slot "landing"
    (cd "$1" && sh tools/checks.sh all)
    free_slot
}

# Several branches on top of one another in a worktree of their own, so that
# the branches themselves stay as they are until main has them.
batch=""
drop_batch() {
    [ -n "$batch" ] || return 0
    [ ! -L "$batch/target" ] || rm -f "$batch/target"
    git -C "$main" worktree remove --force "$batch" 2>/dev/null || rm -rf "$batch"
    batch=""
}
worktree_of() { git -C "$main" worktree list --porcelain | awk -v b="branch refs/heads/$1" '/^worktree /{ w = substr($0, 10) } $0 == b { print w }'; }
stack() {
    tip=$1
    for b in $names; do
        git -C "$batch" checkout -q --detach "$(git -C "$main" rev-parse "refs/landing/$$/$b")"
        git -C "$batch" rebase -q "$tip" || {
            git -C "$batch" rebase --abort 2>/dev/null || true
            echo "$b conflicts with main or with a branch named before it: land the others, then rebase it." >&2
            exit 1
        }
        tip=$(git -C "$batch" rev-parse HEAD)
    done
}

# --- What GitHub built ------------------------------------------------------

# Programs GitHub built from a commit just pushed, checked, into a folder:
# fetch_built <commit> <folder> <workflow> <artifact> <job>. It waits for the
# job, and fails when there is none, or when it or a check beside it did. Taken only from a run of
# this repository's own workflow, started by a push of that very commit to a
# ci/ branch. The archive must have the SHA-256 GitHub noted when the run
# handed it in, and name the commit.
fetch_built() {
    waited=0
    while :; do
        id=$(gh api "repos/$repo/actions/workflows/$3/runs?head_sha=$1&event=push&per_page=20" --jq "[.workflow_runs[] | select(.created_at >= \"$since\" and .head_sha == \"$1\" and .head_repository.full_name == \"$repo\" and .path == \".github/workflows/$3\" and (.head_branch | startswith(\"ci/\")))][0].id // empty" 2>/dev/null) || id=""
        found="" state=""
        if [ -n "$id" ]; then
            found=$(gh api "repos/$repo/actions/runs/$id/artifacts?per_page=100" --jq ".artifacts[] | select(.name == \"$4\" and (.expired | not)) | \"\(.id) \(.digest)\"" 2>/dev/null | head -1) || found=""
            [ -z "$found" ] || break
            state=$(gh api "repos/$repo/actions/runs/$id/jobs?per_page=100" --jq "if any(.jobs[]; (.name | startswith(\"check \")) and .status == \"completed\" and .conclusion != \"success\") then \"completed\" else .jobs[] | select(.name == \"$5\") | .status end" 2>/dev/null) || state=""
        fi
        # The run shows up some seconds after the push; the archive is there
        # before its job ends.
        if [ "$state" = completed ] || { [ -z "$state" ] && [ "$waited" -ge 180 ]; } || [ "$waited" -ge 3600 ]; then return 1; fi
        sleep "$poll"
        waited=$((waited + poll))
    done
    digest=${found#* }
    rm -rf "$2" "$2.zip"
    mkdir -p "$2"
    gh api "repos/$repo/actions/artifacts/${found%% *}/zip" > "$2.zip" 2>/dev/null || return 1
    if [ "$digest" != "sha256:$(shasum -a 256 "$2.zip" | cut -d' ' -f1)" ]; then
        echo "What GitHub sent does not have the SHA-256 it gives for it ($digest): not used." >&2
        return 1
    fi
    unzip -q "$2.zip" -d "$2" || return 1
    if [ "$(cat "$2/commit")" != "$1" ] || ! (cd "$2" && shasum -a 256 -c SHA256SUMS >/dev/null 2>&1); then
        echo "What GitHub sent is not of $1: not used." >&2
        return 1
    fi
}
# Push a commit to a branch of its own, ci/<name>, which starts GitHub's work
# on it: anew, even the same commit as before.
send() {
    pushed="ci/$2"
    git -C "$main" push -q origin --delete "$pushed" >/dev/null 2>&1 || true
    run="" since=$(date -u -v-30S +%Y-%m-%dT%H:%M:%SZ)
    git -C "$main" push -q --force origin "$1:refs/heads/$pushed" 2>/dev/null || { pushed=""; return 1; }
}

case "${1:-status}" in
cargo)
    shift
    take_slot "cargo $*"
    export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
    nice -n 5 cargo "$@"
    ;;
start)
    name=${2:?"a name for the task: tools/task.sh start <name>"}
    git -C "$main" worktree add "$main/.worktrees/$name" -b "$name" main
    place_target "$main/.worktrees/$name" "$name"
    echo "Work in $main/.worktrees/$name, then land it with tools/task.sh land."
    ;;
land)
    shift
    way=${MASSIF_LAND:-github}
    names=""
    for arg in "$@"; do
        case "$arg" in
        --local) way=local ;;
        -*) echo "tools/task.sh land [--local] [<name>...]" >&2; exit 1 ;;
        *) names="$names $arg" ;;
        esac
    done
    if [ -n "$names" ]; then
        # Each branch as it is now: what its session adds later is not landed.
        for b in $names; do
            git -C "$main" rev-parse -q --verify "refs/heads/$b" >/dev/null || { echo "No branch $b." >&2; exit 1; }
            w=$(worktree_of "$b")
            [ "$w" != "$main" ] || { echo "$b is the main checkout's branch." >&2; exit 1; }
            [ -z "$w" ] || clean "$w" || { echo "$b has changes that are not committed ($w)." >&2; exit 1; }
        done
        for b in $names; do git -C "$main" update-ref "refs/landing/$$/$b" "refs/heads/$b"; done
        batch="$main/.worktrees/.land-$$"
        git -C "$main" worktree add -q --detach "$batch" main
        # The build of the first branch serves: only what the others change is
        # compiled again.
        first=$(worktree_of "$(echo $names | cut -d' ' -f1)")
        [ -z "$first" ] || [ ! -d "$first/target" ] || ln -s "$(cd "$first/target" && pwd -P)" "$batch/target"
        dir=$batch what=$(echo $names | sed 's/ /, /g') name=$(echo $names | tr ' ' '+')
    else
        if [ "$here" = "$main" ]; then
            echo "Run this from the task's worktree, not from the main checkout, or name the branches to land." >&2
            exit 1
        fi
        dir=$here
        what=$(git -C "$here" symbolic-ref --short HEAD)
        name=$what
        clean "$here" || { echo "Commit the changes first." >&2; exit 1; }
    fi
    # Checked here, one land at a time from the start: side by side they would
    # choke the machine. Checked on GitHub, the turn is taken once the checks
    # passed, or from the third time that main has moved meanwhile.
    try=1 checked=""
    while :; do
        if [ -z "$land_turn" ] && { [ "$way" = local ] || [ "$try" -ge 3 ]; }; then take_land; fi
        base=$(git -C "$main" rev-parse main)
        if [ -n "$names" ]; then stack "$base"; else git -C "$dir" rebase "$base"; fi
        check_version "$dir"
        head=$(git -C "$dir" rev-parse HEAD)
        if only_docs "$base" "$head"; then
            echo "Only texts and pictures changed: nothing to lint or test."
        elif [ -n "$checked" ] && only_docs "$checked" "$base"; then
            echo "Main gained only texts and pictures since the checks: they still hold."
        else
            check "$dir" "$head" "$name"
            checked=$base
        fi
        [ -n "$land_turn" ] || take_land
        [ "$(git -C "$main" rev-parse main)" != "$base" ] || break
        echo "Main moved during the checks: once more on top of it."
        [ "$try" -ge 2 ] || free_land
        try=$((try + 1))
    done
    clean "$main" || { echo "The main checkout has changes that are not committed: find whose they are (ListAgents) before landing." >&2; exit 1; }
    # What was checked is what lands, whatever was committed here meanwhile.
    [ "$(git -C "$dir" rev-parse HEAD)" = "$head" ] && clean "$dir" || { echo "$dir changed during the checks: commit, and land again." >&2; exit 1; }
    git -C "$main" merge --ff-only "$head"
    git -C "$main" push -q origin main
    # GitHub may still be building the app of this commit: its branch goes,
    # not its run.
    run=""
    drop_pushed
    if [ -n "$names" ]; then
        drop_batch
        for b in $names; do
            w=$(worktree_of "$b")
            if [ "$(git -C "$main" rev-parse "refs/heads/$b")" != "$(git -C "$main" rev-parse "refs/landing/$$/$b")" ] || { [ -n "$w" ] && ! clean "$w"; }; then
                echo "$b went on after it was taken: its worktree stays; rebase it on main."
                continue
            fi
            if [ -n "$w" ]; then
                drop_target "$w"
                git -C "$main" worktree remove --force "$w"
            fi
            git -C "$main" branch -q -D "$b"
        done
    else
        drop_target "$here"
        git -C "$main" worktree remove --force "$here"
        git -C "$main" branch -q -d "$what"
    fi
    echo "Landed $what on main ($(git -C "$main" log --oneline -1 | cut -c1-72)). Tell the other sessions if it touches their files."
    ;;
install)
    take_turn "$lock" "installing Massif"
    land_turn="$held"
    take_slot "installing"
    # Main as it is once this install's turn has come.
    clean "$main" || { echo "The main checkout has changes that are not committed: install once they are landed." >&2; exit 1; }
    head=$(git -C "$main" rev-parse HEAD)
    what=$(git -C "$main" log --oneline -1 "$head" | cut -c1-72)
    app=/Applications/Massif.app/Contents/MacOS/massif
    record="$common/massif-installed"
    # Installed from this commit already (by another session, waited for):
    # the app is still the one it put there.
    if [ "${2:-}" != "--force" ] && [ -f "$app" ] && [ "$(cat "$record" 2>/dev/null)" = "$head $(stat -f %m "$app")" ]; then
        echo "Massif is installed from main already ($what): nothing to build. (--force builds it again.)"
        exit 0
    fi
    [ "$(free_gb)" -ge 4 ] || { echo "Less than 4 GB free: clean some build caches first." >&2; exit 1; }
    # Built from a copy of that commit, in a folder of its own, removed
    # afterwards: a session landing meanwhile changes main's files, not the
    # ones being built.
    build="$main/.worktrees/.install"
    rm -rf "$build"
    mkdir -p "$build"
    git -C "$main" archive --format=tar "$head" | tar -x -C "$build"
    (cd "$build" && MASSIF_COMMIT="$head" sh tools/install-macos.sh)
    echo "$head $(stat -f %m "$app")" > "$record"
    echo "Installed from main ($what)."
    ;;
preview)
    shift
    way=${MASSIF_LAND:-github} names=""
    for arg in "$@"; do
        case "$arg" in
        --local) way=local ;;
        -*) echo "tools/task.sh preview [--local] [<branch>...]" >&2; exit 1 ;;
        *) names="$names $arg" ;;
        esac
    done
    if [ -z "$names" ]; then
        [ "$here" != "$main" ] || { echo "Name the branches to look at, or run this from a task's worktree." >&2; exit 1; }
        names=$(git -C "$here" symbolic-ref --short HEAD)
    fi
    what=$(echo $names | sed 's/ / + /g') name=$(echo $names | tr ' ' '+')
    # Main with each branch merged in, as its worktree is now: what is not
    # committed there is taken too, and nothing there is changed.
    if [ "$way" = local ]; then
        # The same folder each time, so that only what changed is compiled.
        take_turn "$common/massif-preview.lock" "building a preview here"
        land_turn="$held" held=""
        dir="$main/.worktrees/.preview"
        [ -d "$dir" ] || { git -C "$main" worktree add -q --detach "$dir" main; place_target "$dir" .preview; }
        git -C "$dir" merge --abort 2>/dev/null || true
        git -C "$dir" checkout -q --detach --force main
    else
        batch="$main/.worktrees/.preview-$$" dir=$batch
        git -C "$main" worktree add -q --detach "$batch" main
    fi
    shaders="" tips=""
    for b in $names; do
        tip=$(git -C "$main" rev-parse -q --verify "refs/heads/$b") || { echo "No branch $b." >&2; exit 1; }
        w=$(worktree_of "$b")
        if [ -n "$w" ] && ! clean "$w"; then
            edits=$(git -C "$w" stash create) && tip=${edits:-$tip}
            echo "$b: with the edits not committed yet."
        fi
        [ -z "$w" ] || [ -z "$(git -C "$w" ls-files --others --exclude-standard | head -1)" ] || echo "$b: its new files not added to git are left out." >&2
        git -C "$dir" merge -q --no-edit -m "Merge $b" "$tip" >/dev/null || {
            echo "$b conflicts with main or with a branch named before it, in:" >&2
            git -C "$dir" diff --name-only --diff-filter=U >&2
            exit 1
        }
        shaders="$w"
        tips="$tips$b $tip
"
    done
    # A call that names Massif's own folder would let the preview write there.
    if git -C "$dir" grep -nE 'storage_dir\("massif"\)' -- 'crates/massif-app/src/*.rs' >&2; then
        echo "These write in Massif's own folder: use crate::preview::storage_dir() instead." >&2
        exit 1
    fi
    # One commit on main, without the branches' own: only what the preview
    # holds goes to GitHub, not the drafts before it.
    head=$(git -C "$dir" commit-tree "HEAD^{tree}" -p "$(git -C "$main" rev-parse main)" -m "$what" -m "$tips")
    git -C "$dir" checkout -q --detach "$head"
    build="$main/.worktrees/.preview-app-$$"
    mkdir -p "$build"
    built="$build/programs"
    if [ "$way" != local ] && github_there; then
        send "$head" "preview-$name" || { echo "GitHub does not take the push: tools/task.sh preview --local builds it here." >&2; exit 1; }
        echo "GitHub builds the preview of $what."
        fetch_built "$head" "$built" preview.yml "massif-preview-$head" "app preview" || {
            [ -n "$id" ] || { echo "GitHub does not answer: tools/task.sh preview --local builds it here." >&2; exit 1; }
            echo "No preview: https://github.com/$repo/actions/runs/$id" >&2
            job=$(gh api "repos/$repo/actions/runs/$id/jobs" --jq '.jobs[0].id') || exit 1
            gh api "repos/$repo/actions/jobs/$job/logs" 2>/dev/null | sed 's/^[0-9TZ:.-]* //' | grep -E -A12 '^error' | head -60 >&2
            exit 1
        }
        drop_pushed
    else
        [ "$way" = local ] || { echo "GitHub cannot be reached: tools/task.sh preview --local builds it here." >&2; exit 1; }
        take_slot "building the preview"
        (cd "$dir" && CARGO_INCREMENTAL=1 CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} MASSIF_PREVIEW="$what" nice -n 5 cargo build --profile preview -p massif-app -p massif-cli)
        built="$dir/target/preview"
    fi
    sh "$dir/tools/macos/preview-app.sh" "$built" "$what" ${MASSIF_APPLICATIONS:+"$MASSIF_APPLICATIONS"}
    # Its settings start as a copy of Massif's. Its shaders are the
    # worktree's, read again each time one is saved.
    own="${MASSIF_SUPPORT:-$HOME/Library/Application Support}/massif-preview"
    mkdir -p "$own"
    [ -f "$own/app.ron" ] || cp "${own%-preview}/app.ron" "$own/app.ron" 2>/dev/null || true
    rm -f "$own/shaders"
    case "$names" in *" "?*" "*) shaders="" ;; esac
    [ -z "$shaders" ] || ln -s "$shaders/crates/massif-render/src" "$own/shaders"
    echo "Massif Preview holds $what, not checked: open -a 'Massif Preview'."
    [ -z "$shaders" ] || echo "The shaders of massif-render are read from $shaders each time one is saved."
    ;;
notes)
    # Oldest first: by the commit that added each note.
    dir="$here/.github/notes"
    files=$(for f in "$dir"/*.md; do
        [ -f "$f" ] && [ "$(basename "$f")" != README.md ] || continue
        printf '%s\t%s\n' "$(git -C "$here" log --diff-filter=A --format=%ct -1 -- "$f" 2>/dev/null || echo 0)" "$f"
    done | sort -n | cut -f2-)
    [ -n "$files" ] || { echo "No notes waiting in .github/notes."; exit 0; }
    notes="$here/.github/RELEASE_NOTES.md"
    body=$(printf '%s\n' "$files" | while IFS= read -r f; do cat "$f"; printf '\n\n'; done)
    python3 - "$notes" "$body" <<'PY'
import sys
path, body = sys.argv[1], sys.argv[2].strip()
s = open(path).read()
head = s.index("## New in ")
end = s.index("\n", head) + 1
# After the top section's existing paragraphs, before the next section.
nxt = s.find("\n## New in ", end)
cut = nxt + 1 if nxt >= 0 else len(s)
top = s[end:cut].rstrip("\n")
s = s[:end] + (top + "\n\n" if top.strip() else "\n") + body + "\n\n" + s[cut:]
open(path, "w").write(s)
PY
    printf '%s\n' "$files" | while IFS= read -r f; do git -C "$here" rm -q "$f" 2>/dev/null || rm -f "$f"; done
    echo "Moved $(echo "$files" | wc -l | tr -d ' ') notes into $(sed -n 's/^## New in \(.*\)/\1/p' "$notes" | head -1). Review, then commit."
    ;;
status)
    git -C "$main" worktree list
    if clean "$main"; then echo "The main checkout is clean."; else echo "The main checkout has changes that are not committed:"; git -C "$main" status --short --untracked-files=no; fi
    if [ -d "$land_lock" ]; then echo "A land is running (process $(cat "$land_lock/pid" 2>/dev/null || echo ?))."; fi
    for slot in "$common"/massif-build-slot-*.lock; do [ -d "$slot" ] && echo "A build holds $(basename "$slot" .lock) (process $(cat "$slot/pid" 2>/dev/null || echo ?))."; done
    if [ -d "$lock" ]; then echo "An install is running (process $(cat "$lock/pid" 2>/dev/null || echo ?))."; fi
    echo "$(free_gb) GB free."
    if [ -d "$build_disk" ]; then echo "Build caches on $build_disk: $(du -sh "$builds" 2>/dev/null | cut -f1) in $builds, $(df -h "$build_disk" | awk 'NR == 2 { print $4 }') free there."; else echo "$build_disk is not plugged in: builds stay on the Mac."; fi
    ;;
*)
    sed -n '2,38p' "$0" | sed 's/^# \{0,1\}//'
    exit 1
    ;;
esac
