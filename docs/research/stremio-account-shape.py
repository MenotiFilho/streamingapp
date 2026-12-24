#!/usr/bin/env python3
"""Read a real Stremio account and report only its shape.

    python3 docs/research/stremio-account-shape.py

Signs in by Stremio's own link code, so no password is typed here. Every call
after that is a read. The authKey stays in memory and is never printed, and
neither is a name, an e-mail, an address or a Title: only counts, field names
and yes/no answers. It does not call `logout`: the key may be the same one the
approving browser holds, and ending it would sign that browser out.
"""

import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

API = "https://api.strem.io/api/"
LINK = "https://link.stremio.com/api/v2/"
WAIT_SECONDS = 300
EVERY_SECONDS = 3


def call(url, body=None):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(
        url, data, {"Content-Type": "application/json", "User-Agent": "account-shape"}
    )
    try:
        with urllib.request.urlopen(request, timeout=20) as answer:
            return json.load(answer)
    except urllib.error.HTTPError as error:
        return {"error": {"message": f"HTTP {error.code}"}}


def sign_in():
    made = call(LINK + "create?type=Create")["result"]
    print(f"Open {made['link']} on your phone and sign in (code {made['code']}).")
    print(f"Waiting up to {WAIT_SECONDS // 60} minutes...", flush=True)
    query = urllib.parse.urlencode({"type": "Read", "code": made["code"]})
    started = time.monotonic()
    while time.monotonic() - started < WAIT_SECONDS:
        time.sleep(EVERY_SECONDS)
        result = call(LINK + "read?" + query).get("result") or {}
        if result.get("authKey"):
            print(f"link: approved after {time.monotonic() - started:.0f}s; "
                  f"answer fields {sorted(result)}")
            again = call(LINK + "read?" + query).get("result") or {}
            print(f"link: the code can be read twice: {bool(again.get('authKey'))}")
            return result["authKey"]
    sys.exit("link: nobody approved the code in time")


def read(method, key, **params):
    answer = call(API + method, {"authKey": key, **params})
    if "result" not in answer:
        print(f"{method}: refused: {answer.get('error', {}).get('message')}")
        return None
    return answer["result"]


def addons(key):
    result = read("addonCollectionGet", key, type="AddonCollectionGet", update=True)
    if result is None:
        return
    held = result.get("addons") or []
    ids = [addon.get("manifest", {}).get("id") for addon in held]
    urls = [addon.get("transportUrl", "") for addon in held]
    flags = [addon.get("flags") or {} for addon in held]
    print(f"addons: {len(held)}; answer fields {sorted(result)}")
    print(f"  entry fields {sorted({field for addon in held for field in addon})}")
    print(f"  repeated manifest ids: {len(ids) - len(set(ids))}")
    print(f"  protected: {sum(bool(f.get('protected')) for f in flags)}, "
          f"official: {sum(bool(f.get('official')) for f in flags)}")
    print(f"  not ending in /manifest.json: "
          f"{sum(not url.split('?')[0].endswith('/manifest.json') for url in urls)}")
    print(f"  on this machine only: "
          f"{sum(urllib.parse.urlsplit(u).hostname in ('127.0.0.1', 'localhost') for u in urls)}")


def user(key):
    result = read("getUser", key, type="GetUser")
    if result is None:
        return
    profiles = (result.get("premiumPrefs") or {}).get("userProfiles") or {}
    print(f"user: fields {sorted(result)}")
    print(f"  avatar set: {bool(result.get('avatar'))}; profiles: {len(profiles)}; "
          f"profile fields {sorted({f for p in profiles.values() for f in p})}")
    print(f"  signed in to a sub-profile: {bool(result.get('parent_id'))}; "
          f"features {result.get('features')}")


def library(key):
    index = read("datastoreMeta", key, collection="libraryItem")
    items = read("datastoreGet", key, collection="libraryItem", ids=[], all=True)
    if index is None or items is None:
        return
    print(f"library: {len(index)} in the index, {len(items)} documents")
    print(f"  removed: {sum(bool(i.get('removed')) for i in items)}, "
          f"temp: {sum(bool(i.get('temp')) for i in items)}")
    print(f"  fields {sorted({field for item in items for field in item})}")
    print(f"  state fields {sorted({f for i in items for f in (i.get('state') or {})})}")
    kinds = {}
    for item in items:
        prefix = str(item.get("_id", "")).split(":")[0]
        kind = "tt" if prefix.startswith("tt") else prefix if ":" in str(item.get("_id")) else "other"
        kinds[kind] = kinds.get(kind, 0) + 1
    print(f"  id kinds {kinds}")


if __name__ == "__main__":
    auth_key = sign_in()
    addons(auth_key)
    user(auth_key)
    library(auth_key)
