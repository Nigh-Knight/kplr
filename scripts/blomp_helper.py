#!/usr/bin/env python3
import argparse
import json
import os
import sys


APP_DIR = "keplr"


def fail(message):
    print(json.dumps({"ok": False, "error": str(message)}))
    return 1


def ok(**values):
    values["ok"] = True
    print(json.dumps(values))
    return 0


def client():
    try:
        from blomp_api import Blomp
    except ImportError:
        raise RuntimeError("Python package `blomp-api` is not installed; run `pip install blomp-api`")

    email = os.environ.get("KEPLR_BLOMP_EMAIL", "")
    password = os.environ.get("KEPLR_BLOMP_PASSWORD", "")
    if not email or not password:
        raise RuntimeError("missing Blomp credentials")

    return Blomp(email, password)


def root_folder():
    return client().get_root_directory()


def folder_by_name(parent, name):
    try:
        return parent.get_folder_by_name(name)
    except Exception:
        return None


def ensure_app_folder():
    root = root_folder()
    folder = folder_by_name(root, APP_DIR)
    if folder is not None:
        return folder

    root.create_folder(APP_DIR)
    root.reload()
    folder = folder_by_name(root, APP_DIR)
    if folder is None:
        raise RuntimeError("failed to create Blomp keplr folder")
    return folder


def file_by_name(folder, name):
    try:
        return folder.get_file_by_name(name)
    except Exception:
        return None


def run(args):
    if args.command == "ping":
        ensure_app_folder()
        return ok()

    if args.command == "quota":
        root_folder()
        return ok(used_bytes=0, total_bytes=0)

    if args.command == "upload":
        folder = ensure_app_folder()
        thread, _monitor = folder.upload(args.local_path, file_name=args.file_name, replace_if_exists=True)
        thread.join()
        folder.reload()
        if file_by_name(folder, args.file_name) is None:
            raise RuntimeError("upload completed but file was not found")
        return ok(file_id=f"/{APP_DIR}/{args.file_name}")

    if args.command == "download":
        folder = ensure_app_folder()
        file_name = args.file_id.strip("/").split("/")[-1]
        remote_file = file_by_name(folder, file_name)
        if remote_file is None:
            raise FileNotFoundError(file_name)
        thread, _monitor = remote_file.download(args.local_path)
        thread.join()
        return ok()

    if args.command == "delete":
        folder = ensure_app_folder()
        file_name = args.file_id.strip("/").split("/")[-1]
        if file_by_name(folder, file_name) is not None:
            folder.delete(file_name)
            folder.reload()
        return ok()

    raise RuntimeError(f"unknown command: {args.command}")


def main():
    parser = argparse.ArgumentParser()
    subparsers = parser.add_subparsers(dest="command", required=True)
    subparsers.add_parser("ping")
    subparsers.add_parser("quota")

    upload = subparsers.add_parser("upload")
    upload.add_argument("local_path")
    upload.add_argument("file_name")

    download = subparsers.add_parser("download")
    download.add_argument("file_id")
    download.add_argument("local_path")

    delete = subparsers.add_parser("delete")
    delete.add_argument("file_id")

    args = parser.parse_args()
    try:
        return run(args)
    except Exception as error:
        return fail(error)


if __name__ == "__main__":
    sys.exit(main())
