#!/usr/bin/env bash
# The whyshelf checks of this repository, in two modes. The Justfile calls it
# and passes the pinned version (`whyshelf_version`).
#
#   books-gate.sh check  <version>   the shelf is sound; run by `just check`
#   books-gate.sh branch <version>   the branch is tied to approved documents
#                                    and to an open issue; run by `just books-gate`
#
# `branch` learns from the environment what happened. By hand (`just pre-push`)
# all of it is empty; CI sets BOOKS_GATE_EVENT, and for a push BOOKS_GATE_BEFORE,
# BOOKS_GATE_CREATED and BOOKS_GATE_FORCED. `decide_scope` is the one place that
# reads them.
#
# Every failure is collected, printed on stderr with the prefix `books-gate:`,
# and the exit status is 1 if there was one. BOOKS.md ("The books") and
# CONTRIBUTING.md ("Verification") say what each check is for.
#
# It runs on bash 3.2 as well (the /bin/bash of macOS): no `mapfile`, and an
# array that may be empty is expanded as `${a[@]+"${a[@]}"}` under `set -u`.
set -euo pipefail

# The one place that says which changed paths need no document: a branch that
# changes only these needs no `Whyshelf-Within` trailer. Shell globs; `*`
# matches `/` too.
NO_DOCUMENT_PATHS=(
    '.github/*'
    'Justfile'
    'deny.toml'
    'rust-toolchain.toml'
    'Cargo.lock'
    '.gitignore'
    'README.md'
    'CHANGELOG.md'
    'CONTRIBUTING.md'
    'BOOKS.md'
    'AGENTS.md'
    'SECURITY.md'
    'PUBLIC_DEVELOPMENT.md'
    'LICENSE-*'
    '.whyshelf/ledger/*'
)

failed=0

problem() {
    echo "books-gate: $*" >&2
    failed=1
}

finish() {
    if [ "$failed" -ne 0 ]; then
        exit 1
    fi
}

# Stops at once. In a command substitution it ends only that substitution, so the
# caller passes the status on.
fail() {
    echo "books-gate: $*" >&2
    exit 1
}

usage() {
    echo "usage: books-gate.sh check|branch <whyshelf version>" >&2
    exit 2
}

# The answers of whyshelf are read for the pinned version only, so any other
# version stops the run.
require_version() {
    local pin="$1" want got
    want="whyshelf $pin"
    got="$(whyshelf --version)" || {
        echo "books-gate: whyshelf is not installed (want '$want')" >&2
        echo "books-gate: install it with: cargo install --locked whyshelf-cli --version $pin" >&2
        exit 1
    }
    if [ "$got" != "$want" ]; then
        problem "whyshelf version is '$got', the Justfile pins '$want'"
        echo "books-gate: install the pinned version with: cargo install --locked whyshelf-cli --version $pin" >&2
        finish
    fi
}

# Print a command's JSON answer on stderr, one line.
show_json() {
    if ! printf '%s' "$1" | jq -c . >&2 2>/dev/null; then
        printf '%s\n' "$1" >&2
    fi
}

# `book:KEY` -> `KEY`
bare() {
    printf '%s' "${1#*:}"
}

mode_check() {
    local out rc=0
    require_version "$1"

    out="$(whyshelf check)" || rc=$?
    if [ "$rc" -ne 0 ]; then
        problem "whyshelf check failed:"
        show_json "$out"
    fi

    rc=0
    whyshelf fmt --check >/dev/null || rc=$?
    if [ "$rc" -ne 0 ]; then
        problem "a document is not in form; run 'whyshelf fmt'"
    fi

    # Presence of `issues` is `check`'s job (the field is required); the form
    # of each entry is not expressible in the declaration.
    local status findings key finding got issues issue
    status="$(whyshelf status)" || {
        problem "whyshelf status failed"
        finish
    }
    findings="$(printf '%s' "$status" | jq -r '.docs[].doc.key | select(startswith("finding:"))')" || {
        problem "whyshelf status gave no readable list of documents"
        finish
    }
    while IFS= read -r key; do
        [ -n "$key" ] || continue
        finding="$(bare "$key")"
        got="$(whyshelf get "$finding")" || {
            problem "whyshelf get $finding failed"
            continue
        }
        issues="$(printf '%s' "$got" | jq -r '.content.fields.issues // [] | .[]')" || {
            problem "whyshelf get $finding gave no readable issues"
            continue
        }
        while IFS= read -r issue; do
            [ -n "$issue" ] || continue
            if ! [[ "$issue" =~ ^#[1-9][0-9]*$ ]]; then
                problem "finding $finding: issues entry '$issue' is not of the form #<n>"
            fi
        done <<<"$issues"
    done <<<"$findings"

    finish
    echo "books-gate: check ok"
}

# Stops unless there is a commit in `$1..HEAD`; `$2` is the hint printed with it.
require_range() {
    local count
    count="$(git rev-list --count "${1}..HEAD")" || fail "git rev-list of ${1}..HEAD failed"
    if [ "$count" -eq 0 ]; then
        fail "no commit between $1 and HEAD, so there is nothing to check ($2)"
    fi
}

# Decides which range a `branch` run looks at and which checks it runs, and prints
# `<scope> <base>`. This is the only place that reads the event, so the run after
# it sees one value, and does not look at the event or at `before` again:
#
#   all   every check, over base..HEAD
#   tree  the checks of the tree only, over base..HEAD
#   none  nothing is run, and base is empty
#
#   BOOKS_GATE_EVENT          base                       scope
#   empty, pull_request       merge-base origin/main     all (an empty range fails)
#   push, CREATED or FORCED   -                          fails: not each true or false, or both true
#   push, FORCED true         -                          fails: history was rewritten
#   push, CREATED true        -                          none: there is no earlier state to compare with
#   push, otherwise           BOOKS_GATE_BEFORE          tree (fails if BEFORE is no commit here, or the range is empty)
#   workflow_dispatch         -                          none
#   anything else             -                          fails
decide_scope() {
    local event="${BOOKS_GATE_EVENT:-}" before="${BOOKS_GATE_BEFORE:-}"
    local created="${BOOKS_GATE_CREATED:-}" forced="${BOOKS_GATE_FORCED:-}" base
    case "$event" in
        '' | pull_request)
            git rev-parse --verify --quiet origin/main >/dev/null || fail "origin/main is not there; fetch it"
            base="$(git merge-base origin/main HEAD)" || fail "git merge-base of origin/main and HEAD failed"
            require_range "$base" "on main, run this on a branch"
            echo "all $base"
            ;;
        push)
            case "${created}:${forced}" in
                true:false | false:true | false:false) ;;
                *) fail "BOOKS_GATE_CREATED is '$created' and BOOKS_GATE_FORCED is '$forced'; each must be true or false, and not both true" ;;
            esac
            if [ "$forced" = true ]; then
                fail "this push rewrote history, which the gate cannot check; the maintainer looks at it"
            fi
            if [ "$created" = true ]; then
                echo "books-gate: this push created the branch, so there is no earlier state to compare with; nothing is run (just check covers the shelf)" >&2
                echo "none"
                return
            fi
            git rev-parse --verify --quiet "${before}^{commit}" >/dev/null || fail "BOOKS_GATE_BEFORE '$before' is not a commit here"
            require_range "$before" "the push added no commit"
            echo "tree $before"
            ;;
        workflow_dispatch)
            echo "books-gate: a manual run has no change to check; nothing is run" >&2
            echo "none"
            ;;
        *)
            fail "unknown BOOKS_GATE_EVENT '$event'"
            ;;
    esac
}

# The paths given (the changed ones) that no verification names. No document
# reaches such a path, so `within` cannot tell what a change to it touches. The
# cover in `.whyshelf/books.toml` says which paths are expected to be named, and
# `whyshelf check` answers which are not, in three parts: a shelf that cannot be
# read, a shelf with a fault, and the lists.
check_reach() {
    local out rc=0 unreached path
    out="$(whyshelf check)" || rc=$?
    if ! printf '%s' "$out" | jq -e 'has("artifact_uncovered") and has("artifact_exempt") and has("artifact_exemption_unneeded")' >/dev/null 2>&1; then
        problem "whyshelf check gave no answer that can be read, so which changed paths a verification names cannot be decided"
        return
    fi
    if [ "$rc" -ne 0 ]; then
        problem "whyshelf check failed, so which changed paths a verification names cannot be decided:"
        show_json "$out"
        return
    fi
    # An exempt path stays unreached until a verification names it.
    unreached="$(printf '%s' "$out" | jq -r '
        def names: map(if type == "object" then .name else . end);
        ((.artifact_exempt | names) - (.artifact_exemption_unneeded | names)) as $exempt
        | ((.artifact_uncovered | names) + $exempt)[]')" || {
        problem "whyshelf check gave no readable list of the paths no verification names"
        return
    }
    for path in "$@"; do
        if grep -qxF -- "$path" <<<"$unreached"; then
            problem "$path is not named by any verification; name it in a verification's tests first"
        fi
    done
}

mode_branch() {
    local decided scope base rc=0 out
    require_version "$1"

    decided="$(decide_scope)" || exit 1
    read -r scope base <<<"$decided"
    if [ "$scope" = none ]; then
        echo "books-gate: branch ok (nothing was run)"
        return
    fi

    out="$(whyshelf gate --since "$base")" || rc=$?
    if [ "$rc" -ne 0 ]; then
        problem "whyshelf gate --since $base failed:"
        printf '%s' "$out" | jq -r '.text // .' >&2 || printf '%s\n' "$out" >&2
    fi

    local changed=() diffnames
    diffnames="$(git diff --name-only --no-renames "$base" HEAD)" || {
        problem "git diff of $base and HEAD failed"
        finish
    }
    IFS=$'\n' read -r -d '' -a changed <<<"$diffnames" || true
    check_reach ${changed[@]+"${changed[@]}"}

    if [ "$scope" = tree ]; then
        echo "books-gate: this is a push; the ties to an issue and to documents were checked on the pull request" >&2
        finish
        echo "books-gate: gate over ${base}..HEAD ok"
        return
    fi

    # The issues the branch refers to.
    local refs=() ref messages text
    messages="$(git log --format=%B "${base}..HEAD")" || {
        problem "git log of ${base}..HEAD failed"
        finish
    }
    text="$(printf '%s\n' "$messages" | { grep -oE '^Refs #[0-9]+' || true; } | sed 's/^Refs #//' | sort -un)"
    IFS=$'\n' read -r -d '' -a refs <<<"$text" || true
    if [ "${#refs[@]}" -eq 0 ]; then
        problem "no commit of ${base}..HEAD has a 'Refs #<n>' line"
    else
        if ! command -v gh >/dev/null 2>&1; then
            problem "gh is not installed; it is needed to read the state of the issues"
        else
            local state
            for ref in "${refs[@]}"; do
                if ! state="$(gh issue view "$ref" --json state --jq .state 2>/dev/null)"; then
                    problem "gh could not read issue #$ref (is gh authenticated?)"
                elif [ "$state" != "OPEN" ]; then
                    problem "Refs #$ref is $state, not OPEN"
                fi
            done
        fi
    fi

    # A `Whyshelf-Within:` line that git does not read as a trailer (it is not
    # in the last paragraph of the message) would be ignored, so fail on it.
    local commit hashes body found
    hashes="$(git rev-list "${base}..HEAD")" || {
        problem "git rev-list of ${base}..HEAD failed"
        finish
    }
    while IFS= read -r commit; do
        [ -n "$commit" ] || continue
        body="$(git log -1 --format=%B "$commit")" || {
            problem "git log of $commit failed"
            continue
        }
        if printf '%s\n' "$body" | grep -q '^Whyshelf-Within:'; then
            found="$(git log -1 --format='%(trailers:key=Whyshelf-Within,valueonly)' "$commit")" || {
                problem "git log of $commit failed"
                continue
            }
            # Every Whyshelf-Within line of the message must be one git reads
            # as a trailer (one value line each); a line higher up is not.
            if [ "$(printf '%s\n' "$body" | grep -c '^Whyshelf-Within:')" -gt "$(printf '%s\n' "$found" | grep -c '[^[:space:]]')" ]; then
                problem "commit $(git rev-parse --short "$commit") has a Whyshelf-Within line that git does not read as a trailer; make it the last paragraph of the message"
            fi
        fi
    done <<<"$hashes"

    # The changed paths that need a document.
    local needs=() path glob matched
    for path in ${changed[@]+"${changed[@]}"}; do
        matched=0
        for glob in "${NO_DOCUMENT_PATHS[@]}"; do
            # shellcheck disable=SC2053
            if [[ "$path" == $glob ]]; then
                matched=1
                break
            fi
        done
        [ "$matched" -eq 1 ] || needs+=("$path")
    done
    if [ "${#needs[@]}" -eq 0 ]; then
        echo "books-gate: no document needed; changed: ${changed[*]:-(nothing)}" >&2
        finish
        echo "books-gate: branch ok"
        return
    fi

    # The documents the commits name.
    local within=() doc trailers
    trailers="$(git log --format='%(trailers:key=Whyshelf-Within,valueonly,separator=%x2C)' "${base}..HEAD")" || {
        problem "git log of the trailers of ${base}..HEAD failed"
        finish
    }
    IFS=$'\n' read -r -d '' -a within < <(printf '%s\n' "$trailers" | tr ', \t' '\n\n\n' | sed '/^$/d' | sort -u) || true
    if [ "${#within[@]}" -eq 0 ]; then
        problem "no 'Whyshelf-Within' trailer in ${base}..HEAD, and these paths need a document: ${needs[*]}"
        finish
    fi

    # The chain of the named documents: each one, what it stands on, and the
    # verifications that check a decision among them.
    local set=() trace key
    add_to_set() {
        local k
        for k in "$@"; do
            [ -n "$k" ] || continue
            case " ${set[*]:-} " in
                *" $k "*) ;;
                *) set+=("$k") ;;
            esac
        done
    }
    local known root text2
    known="$(whyshelf status)" || {
        problem "whyshelf status failed"
        finish
    }
    for doc in "${within[@]}"; do
        if ! trace="$(whyshelf trace "$(bare "$doc")" 2>/dev/null)"; then
            problem "Whyshelf-Within names '$doc', which whyshelf does not know"
            continue
        fi
        root="$(printf '%s' "$trace" | jq -r '.root.doc.key // empty')" || {
            problem "whyshelf trace $doc gave no readable answer"
            continue
        }
        if [ -z "$root" ]; then
            problem "whyshelf trace $doc names no document as its root"
            continue
        fi
        add_to_set "$root"
        text2="$(printf '%s' "$trace" | jq -r '.upstream[] | select(.to.state == "resolved") | .to.doc.key')" || {
            problem "whyshelf trace $doc gave no readable upstream"
            continue
        }
        IFS=$'\n' read -r -d '' -a keys <<<"$text2" || true
        add_to_set "${keys[@]:-}"
    done
    local snapshot=("${set[@]:-}")
    for key in "${snapshot[@]}"; do
        case "$key" in
            decision:*)
                trace="$(whyshelf trace "$(bare "$key")")" || {
                    problem "whyshelf trace $key failed"
                    continue
                }
                text2="$(printf '%s' "$trace" | jq -r '.downstream[] | select(.link == "checks") | .from.key')" || {
                    problem "whyshelf trace $key gave no readable downstream"
                    continue
                }
                IFS=$'\n' read -r -d '' -a keys <<<"$text2" || true
                add_to_set "${keys[@]:-}"
                ;;
        esac
    done

    # The issues the findings of the chain are worked on in.
    local reach=() issue got2
    for key in "${set[@]:-}"; do
        case "$key" in
            finding:*)
                got2="$(whyshelf get "$(bare "$key")")" || {
                    problem "whyshelf get $key failed"
                    continue
                }
                text2="$(printf '%s' "$got2" | jq -r '.content.fields.issues // [] | .[]')" || {
                    problem "whyshelf get $key gave no readable issues"
                    continue
                }
                IFS=$'\n' read -r -d '' -a keys <<<"$text2" || true
                for issue in "${keys[@]:-}"; do
                    reach+=("${issue#\#}")
                done
                ;;
        esac
    done
    for ref in "${refs[@]:-}"; do
        [ -n "$ref" ] || continue
        case " ${reach[*]:-} " in
            *" $ref "*) ;;
            *) problem "Refs #$ref is reached by no finding of the named documents (${set[*]:-none})" ;;
        esac
    done

    # Every document of the chain is approved and holds.
    local row declared standing owed=()
    for key in "${set[@]:-}"; do
        [ -n "$key" ] || continue
        row="$(printf '%s' "$known" | jq -r --arg k "$key" '.docs[] | select(.doc.key == $k) | "\(.declared) \(.standing)"')"
        if [ "$row" != "approved fresh" ]; then
            owed+=("$key (${row:-unknown})")
        fi
    done
    if [ "${#owed[@]}" -gt 0 ]; then
        problem "approval owed by the maintainer: ${owed[*]}"
    fi

    finish
    echo "books-gate: branch ok"
}

[ "$#" -eq 2 ] || usage
case "$1" in
    check) mode_check "$2" ;;
    branch) mode_branch "$2" ;;
    *) usage ;;
esac
