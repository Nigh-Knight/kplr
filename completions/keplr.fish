complete -c keplr -e

function __fish_keplr_manifest_path
    if set -q XDG_CONFIG_HOME
        echo "$XDG_CONFIG_HOME/keplr/manifest.db"
    else
        echo "$HOME/.config/keplr/manifest.db"
    end
end

function __fish_keplr_recover_ids
    set -l manifest (__fish_keplr_manifest_path)
    if not test -f "$manifest"
        return
    end

    if command -sq sqlite3
        sqlite3 -separator \t "$manifest" "SELECT substr(id, 1, 8), original_name FROM files WHERE status = 'active' ORDER BY created_at DESC;"
        return
    end

    if command -sq python3
        python3 -c '
import sqlite3
import sys

conn = sqlite3.connect(sys.argv[1])
for file_id, original_name in conn.execute(
    "SELECT substr(id, 1, 8), original_name FROM files WHERE status = '\''active'\'' ORDER BY created_at DESC"
):
    print(f"{file_id}\t{original_name}")
' "$manifest"
    end
end

function __fish_keplr_needs_recover_id
    set -l tokens (commandline -opc)
    set -l current_token (commandline -ct)

    if test (count $tokens) -eq 2
        return 0
    end

    if test (count $tokens) -eq 3
        and test -n "$current_token"
        return 0
    end

    return 1
end

complete -c keplr -f
complete -c keplr -n "not __fish_seen_subcommand_from init shard recover list status" -a init -d "First-time setup"
complete -c keplr -n "not __fish_seen_subcommand_from init shard recover list status" -a shard -d "Encrypt and distribute a file"
complete -c keplr -n "not __fish_seen_subcommand_from init shard recover list status" -a recover -d "Reconstruct a file from its file ID"
complete -c keplr -n "not __fish_seen_subcommand_from init shard recover list status" -a list -d "Show backups"
complete -c keplr -n "not __fish_seen_subcommand_from init shard recover list status" -a status -d "Provider health"

complete -c keplr -n "__fish_seen_subcommand_from shard" -s t -l threshold -r -d "Sharding threshold"
complete -c keplr -n "__fish_seen_subcommand_from shard" -s n -l total-shards -r -d "Total shard count"
complete -c keplr -n "__fish_seen_subcommand_from shard" -a "(__fish_complete_path)" -d "File to shard"
complete -c keplr -n "__fish_seen_subcommand_from recover" -s o -l output -r -F -d "Recovered output path"

complete -c keplr -n "__fish_seen_subcommand_from recover; and __fish_keplr_needs_recover_id" -a "(__fish_keplr_recover_ids)" -d "Recoverable file"
