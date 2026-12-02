#!/bin/bash
set -uo pipefail
SRC=${SRC:-$(cd "$(dirname "$0")/.." && pwd)}
IN=${SECWATCH_IN:-${RUNNER_TEMP:?RUNNER_TEMP or SECWATCH_IN is required}/secwatch-in}
REPO=${GITHUB_REPOSITORY:?GITHUB_REPOSITORY is required}
DRY=${SECWATCH_DRY_RUN:-false}
AUTOMERGE=${SECWATCH_AUTOMERGE:-false}
SW=$SRC/scripts/secwatch.sh
TMP=$(mktemp -d)
BOT_NAME=kwickos-bot
BOT_MAIL=bot@users.noreply.github.com
KEY_RE='^[A-Za-z0-9:._+-]{1,120}$'

log() { printf 'secwatch-propose: %s\n' "$*" >&2; }
run() {
	if [ "$DRY" = true ]; then
		printf '[dry-run]'
		printf ' %q' "$@"
		printf '\n'
	else
		"$@"
	fi
}
safe() { printf '%s' "$*" | tr -d '`\r' | tr '\n\t' '  ' | sed 's/@/\&#64;/g'; }

setup_git() {
	cd "$SRC" || exit 1
	git config user.name "$BOT_NAME"
	git config user.email "$BOT_MAIL"
	if [ -n "${GH_TOKEN:-}" ]; then
		local b64
		b64=$(printf 'x-access-token:%s' "$GH_TOKEN" | base64 -w0)
		echo "::add-mask::$b64"
		export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0="http.https://github.com/.extraheader" GIT_CONFIG_VALUE_0="AUTHORIZATION: basic $b64"
	fi
}

ensure_labels() {
	run gh label create security --repo "$REPO" --color B60205 --description "Security updates and advisories" --force > /dev/null 2>&1
	run gh label create secwatch --repo "$REPO" --color 5319E7 --description "Opened by the security watcher" --force > /dev/null 2>&1
	run gh label create dependencies --repo "$REPO" --color 0366D6 --description "Dependency updates" --force > /dev/null 2>&1
}

version_gt() { [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$1" ]; }

next_version() {
	local v
	v=$(SRC=$SRC "$SW" bump-version) || return 1
	while [ -s "$TMP/claimed" ] && ! version_gt "$v" "$(cat "$TMP/claimed")"; do
		v=$(SRC=$SRC "$SW" bump-version) || return 1
	done
	echo "$v" > "$TMP/claimed"
	echo "$v"
}

pr_number() { gh pr list --repo "$REPO" --head "$1" --state open --json number --jq '.[0].number // empty' 2> /dev/null; }

remote_tree() {
	git fetch -q origin "refs/heads/$1:refs/remotes/origin/$1" 2> /dev/null || return 1
	git rev-parse "refs/remotes/origin/$1^{tree}"
}

close_stale() {
	local branch=$1 n
	n=$(pr_number "$branch")
	[ -z "$n" ] || run gh pr close "$n" --repo "$REPO" --delete-branch --comment "No longer needed: the watcher found nothing left to change for this group." > /dev/null
	return 0
}

publish() {
	local branch=$1 title=$2 body=$3 merge=$4 n rt new pushed=false
	new=$(git rev-parse 'HEAD^{tree}')
	rt=$(remote_tree "$branch" || true)
	if [ "$new" != "$rt" ]; then
		run git push --force origin "HEAD:refs/heads/$branch" || { log "push of $branch failed"; return 1; }
		pushed=true
	else
		log "$branch is already up to date"
	fi
	n=$(pr_number "$branch")
	if [ -n "$n" ]; then
		run gh pr edit "$n" --repo "$REPO" --title "$title" --body-file "$body" > /dev/null
	else
		run gh pr create --repo "$REPO" --base main --head "$branch" --title "$title" --body-file "$body" --label security --label dependencies > /dev/null || { log "pr create for $branch failed"; return 1; }
		n=$(pr_number "$branch")
	fi
	if [ "$pushed" = true ]; then
		for w in build.yml pins.yml security.yml; do
			run gh workflow run "$w" --repo "$REPO" --ref "$branch" > /dev/null 2>&1 || log "could not start $w on $branch"
		done
	fi
	if [ "$merge" = true ] && [ "$AUTOMERGE" = true ] && [ -n "$n" ]; then
		run gh pr merge "$n" --repo "$REPO" --auto --squash > /dev/null 2>&1 || log "auto-merge could not be enabled on #$n (needs allow-auto-merge and required checks on main)"
	fi
}

pins_class() {
	local cls=$1 branch=$2 title_prefix=$3 merge=$4 names
	local plan=$IN/upstream/plan.tsv sub=$TMP/plan.$cls
	[ -f "$plan" ] || return 0
	awk -F'\t' -v c="$cls" '$1 == "bump" && $7 == c { n[$2] = 1 } { lines[NR] = $0 } END { for (i = 1; i <= NR; i++) { split(lines[i], f, "\t"); if (f[1] == "bump" && f[7] == c) print lines[i]; else if (f[1] == "droppatch" && ("openssl" in n)) print lines[i] } }' "$plan" > "$sub"
	names=$(awk -F'\t' '$1 == "bump" { printf "%s %s -> %s, ", $2, $3, $4 }' "$sub" | sed 's/, $//')
	if [ ! -s "$sub" ]; then
		close_stale "$branch"
		return 0
	fi
	git checkout -q -B "$branch" origin/main || return 1
	"$SW" validate "$sub" || { log "plan for $cls failed validation"; return 1; }
	SRC=$SRC "$SW" apply "$sub" || { log "plan for $cls could not be applied"; git reset -q --hard origin/main; return 1; }
	local ver
	ver=$(next_version) || return 1
	local body=$TMP/body.$cls.md
	{
		echo "Automated by the security watcher (scripts/secwatch.sh). Merging this releases KwickOS $ver."
		echo
		echo "| component | from | to | signer | sha256 | why |"
		echo "|---|---|---|---|---|---|"
		awk -F'\t' '$1 == "bump" { printf "| %s | %s | %s | `%s` | `%s` | %s |\n", $2, $3, $4, $8, $5, $9 }' "$sub" | sed 's/@/\&#64;/g'
		awk -F'\t' '$1 == "droppatch" { printf "\nDropped %s: the pinned fix is already part of the new OpenSSL source (the reversed patch applies cleanly).\n", $2 }' "$sub"
		echo
		if [ "$cls" = auto ]; then
			echo "Every artifact was verified against signing keys pinned in config/secwatch (PGP, or Sigstore identity for Python) before its sha256 was recorded; the upstream is the only source of truth, nothing was trusted on first use. The bump stays within the patch series (or a compatible series that fixes a published advisory)."
			echo "This PR is merged automatically once the required checks (build, security, lean-verify) pass."
		else
			echo "These upstreams do not publish a signature. The sha256 is the hash of the file that was fetched over TLS and cross-checked against the upstream-published checksum where one exists. Review the upstream release notes before merging; the pull request is never merged automatically."
		fi
	} > "$body"
	git add -A config scripts VERSION
	git commit -q -m "security: $title_prefix $names" -m "Verified by scripts/secwatch.sh. VERSION $ver." || { log "nothing to commit for $cls"; return 0; }
	local title="security: $title_prefix $names"
	publish "$branch" "${title:0:200}" "$body" "$merge"
}

gomod_class() {
	local plan=$IN/gomod/gomod/plan.tsv branch=secwatch/gomod mod ver body=$TMP/body.gomod.md n=0
	[ -f "$plan" ] || return 0
	if [ ! -s "$plan" ]; then
		close_stale "$branch"
		return 0
	fi
	git checkout -q -B "$branch" origin/main || return 1
	while IFS=$'\t' read -r kind mod; do
		[ "$kind" = gomod ] || continue
		case $mod in kpkg | kwick-agents) ;; *) log "unexpected module $mod"; return 1 ;; esac
		[ -f "$IN/gomod/gomod/$mod/go.mod" ] && [ -f "$IN/gomod/gomod/$mod/go.sum" ] || return 1
		head -n 1 "$IN/gomod/gomod/$mod/go.mod" | grep -q '^module kwickos.dev/' || return 1
		if grep -qE '^[[:space:]]*replace[[:space:]]' "$IN/gomod/gomod/$mod/go.mod" && ! grep -qE '^[[:space:]]*replace[[:space:]]' "$SRC/src/$mod/go.mod"; then log "go.mod for $mod adds a replace directive"; return 1; fi
		cp "$IN/gomod/gomod/$mod/go.mod" "$SRC/src/$mod/go.mod"
		cp "$IN/gomod/gomod/$mod/go.sum" "$SRC/src/$mod/go.sum"
		n=$((n + 1))
	done < "$plan"
	[ "$n" -gt 0 ] || return 0
	ver=$(next_version) || return 1
	{
		echo "Automated by the security watcher. Merging this releases KwickOS $ver."
		echo
		echo "Patch-level Go module updates (go get -u=patch), plus the fixed versions govulncheck asked for, followed by go mod tidy. Go build, go vet and go test passed in a read-only job, and go.sum is checked against the Go checksum database."
		echo
		git diff --stat origin/main -- src | sed 's/^/    /'
		echo
		echo "This PR is merged automatically once the required checks pass."
	} > "$body"
	git add -A src VERSION
	git commit -q -m "security: update Go modules" -m "go get -u=patch, govulncheck fixes and go mod tidy. VERSION $ver." || return 0
	publish "$branch" "security: update Go modules" "$body" true
}

sync_issues() {
	local existing key sev title detail marker body number seen=$TMP/seen.txt complete=true
	: > "$seen"
	[ -f "$IN/upstream/status" ] && [ -f "$IN/gomod/status" ] || complete=false
	existing=$(gh issue list --repo "$REPO" --label secwatch --state open --limit 200 --json number,body 2> /dev/null || echo '[]')
	local f
	for f in "$IN/upstream/findings.tsv" "$IN/gomod/findings.tsv"; do
		[ -f "$f" ] || continue
		while IFS=$'\t' read -r key sev title detail; do
			[[ $key =~ $KEY_RE ]] || continue
			case $sev in high | medium | low) ;; *) continue ;; esac
			echo "$key" >> "$seen"
			marker="<!-- secwatch-key: $key -->"
			body=$TMP/issue.md
			{
				echo "$marker"
				echo "**Severity:** $sev"
				echo
				safe "$title"
				echo
				echo
				echo "~~~~"
				safe "$detail" | sed 's/~~~~/~~/g'
				echo
				echo "~~~~"
				echo
				echo "Opened and kept current by the security watcher (.github/workflows/security-watch.yml). It closes this issue when the condition is gone. The watcher could not fix this by itself."
			} > "$body"
			number=$(jq -r --arg m "$marker" '[.[] | select(.body | contains($m))][0].number // empty' <<< "$existing")
			if [ -n "$number" ]; then
				if [ "$(jq -r --argjson n "$number" '.[] | select(.number == $n) | .body' <<< "$existing" | tr -d '\r')" != "$(tr -d '\r' < "$body")" ]; then
					run gh issue edit "$number" --repo "$REPO" --body-file "$body" > /dev/null
				fi
			else
				run gh issue create --repo "$REPO" --title "security: $(safe "$title" | cut -c1-180)" --body-file "$body" --label security --label secwatch > /dev/null
			fi
		done < "$f"
	done
	[ "$complete" = true ] || { log "a scan job did not complete; open issues are left as they are"; return 0; }
	while IFS=$'\t' read -r number key; do
		[ -n "$key" ] || continue
		grep -qxF "$key" "$seen" && continue
		run gh issue close "$number" --repo "$REPO" --comment "The watcher no longer reports this: it is resolved." > /dev/null
	done < <(jq -r '.[] | [.number, (.body | capture("secwatch-key: (?<k>[^ ]+) -->").k // "")] | @tsv' <<< "$existing")
}

refresh_branch() {
	local branch=$1 w
	setup_git
	git fetch -q origin main "$branch" || return 1
	git checkout -q -B "$branch" "origin/$branch" || return 1
	git rebase -q origin/main || { git rebase --abort > /dev/null 2>&1; return 1; }
	run git push -q --force origin "HEAD:refs/heads/$branch" || return 1
	for w in build.yml pins.yml security.yml; do
		run gh workflow run "$w" --repo "$REPO" --ref "$branch" > /dev/null 2>&1 || true
	done
	git checkout -q -f origin/main 2> /dev/null
	return 0
}

heal() {
	local now prs number branch sha runs w latest
	now=$(date -u +%s)
	prs=$(gh pr list --repo "$REPO" --state open --json number,headRefName,headRefOid,autoMergeRequest --jq '.[] | select(.headRefName | startswith("secwatch/")) | select(.autoMergeRequest != null) | [.number, .headRefName, .headRefOid] | @tsv' 2> /dev/null) || return 0
	while IFS=$'	' read -r number branch sha; do
		[ -n "$sha" ] || continue
		runs=$(gh run list --repo "$REPO" --branch "$branch" --limit 60 --json databaseId,workflowName,status,conclusion,headSha,createdAt 2> /dev/null) || continue
		jq -r --argjson now "$now" '.[] | select(.status == "queued" or .status == "waiting" or .status == "pending") | select(($now - (.createdAt | fromdateiso8601)) > 2700) | .databaseId' <<< "$runs" | while read -r id; do
			run gh run cancel "$id" --repo "$REPO" > /dev/null 2>&1 && log "cancelled run $id stuck in the queue on $branch"
		done
		runs=$(gh run list --repo "$REPO" --branch "$branch" --limit 60 --json databaseId,workflowName,status,conclusion,headSha,createdAt 2> /dev/null) || continue
		good=0
		for w in build pins security; do
			latest=$(jq -r --arg w "$w" --arg s "$sha" --argjson now "$now" '[.[] | select(.workflowName == $w and .headSha == $s) | select((.status == "completed") or (($now - (.createdAt | fromdateiso8601)) <= 2700))] | sort_by(.createdAt) | last | if . == null then "none" elif .status != "completed" then "active" else .conclusion end' <<< "$runs")
			case $latest in
			success) good=$((good + 1)) ;;
			active) ;;
			*)
				run gh workflow run "$w.yml" --repo "$REPO" --ref "$branch" > /dev/null 2>&1 && log "started $w on $branch (#$number): last result $latest"
				;;
			esac
		done
		if [ "$good" = 3 ] && [ "$(gh pr view "$number" --repo "$REPO" --json mergeStateStatus --jq .mergeStateStatus 2> /dev/null)" = BLOCKED ]; then
			refresh_branch "$branch" && log "rebased $branch onto main to replace stale check results on #$number"
		fi
		run gh pr merge "$number" --repo "$REPO" --auto --squash > /dev/null 2>&1 || true
	done <<< "$prs"
}

main() {
	setup_git
	ensure_labels
	git fetch -q origin main || exit 1
	if [ -f "$IN/upstream/status" ]; then
		pins_class auto secwatch/pins-auto "update verified pinned sources:" true
		git checkout -q -f origin/main 2> /dev/null
		pins_class review secwatch/pins-review "review pinned sources without upstream signatures:" false
		git checkout -q -f origin/main 2> /dev/null
	fi
	if [ -f "$IN/gomod/status" ]; then
		gomod_class
		git checkout -q -f origin/main 2> /dev/null
	fi
	sync_issues
	heal
}

if [ "${1:-}" = heal ]; then
	heal
else
	main
fi
