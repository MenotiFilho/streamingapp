#!/usr/bin/env python3
"""Ask a real Stremio account how its profiles work, and report only the shape.

    python3 docs/research/stremio-profiles-shape.py

Run it in a terminal (it refuses a pipe), with at least two profiles on the
account: one with a PIN and one without answer the most. Save a different Title
in each profile's Library first. It signs in by Stremio's own link code; where
the code's page lets you approve from an extra profile, run it a second time that
way. PINs and profile names are typed at hidden prompts, never taken from
arguments or the environment.

It does not write to the account: `request` can reach only the addresses in
`URLS`. It does not create, change or delete a profile, does not call `logout`
(the key may be the approving browser's, and the profile keys it is given are
left as they are), and writes nothing to disk. `addonCollectionGet` is sent with
`update: false`: the official client sends true, and whether the server stores
anything then cannot be read from the client's code.

Wrong PINs may lock a profile, so one wrong and one empty PIN are sent last,
only if you say yes and type the name of the extra profile they go to. What is
printed: field names, counts, types, yes/no, numeric error codes and the words of
a refusal that are in `WORDS`.
An empty or null PIN otherwise goes only to a profile whose `hasPin` is false,
or, where the list does not say, one you answer has no PIN.

Request and answer shapes: stremio-core d105b904, `types/api/request.rs`,
`types/api/response.rs`, `models/ctx/update_profile.rs`.
"""

import collections
import getpass
import http.client
import json
import re
import sys
import termios
import time
import urllib.error
import urllib.parse
import urllib.request
import warnings

API = "https://api.strem.io/api/"
LINK = "https://link.stremio.com/api/v2/"
WAIT_SECONDS = 300
EVERY_SECONDS = 3

# The allowlist. Nothing that is not named here can be asked.
URLS = {
    "link/create": LINK + "create?type=Create",
    "link/read": LINK + "read",
    "getUser": API + "getUser",
    "addonCollectionGet": API + "addonCollectionGet",
    "datastoreMeta": API + "datastoreMeta",
    "datastoreGet": API + "datastoreGet",
    "premiumPrefs/authenticateProfile": API + "premiumPrefs/authenticateProfile",
}

# The only words of a server's message that are shown; anything else becomes "_".
WORDS = set("""a account allowed already an and answer are auth be blocked by can cannot
code does error exist expired failed for found has have incorrect invalid is key
locked many master match missing must network no not object of or parent pin
premium profile required requires session string the this to token too try
unauthorized user wrong""".split())


class Local(str):
    """A failure this script saw itself. No JSON answer can hold one."""


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None  # a redirect would leave the allowlist


OPENER = urllib.request.build_opener(NoRedirect)


def request(method, body=None, query=None):
    """The only function that touches the network. Answers a dict, never raises
    for an HTTP or network failure."""
    if method not in URLS:
        raise PermissionError("method not allowed")
    url = URLS[method] + ("?" + urllib.parse.urlencode(query) if query else "")
    data = None if body is None else json.dumps(body).encode()
    headers = {"Content-Type": "application/json", "User-Agent": "profiles-shape"}
    try:
        with OPENER.open(urllib.request.Request(url, data, headers), timeout=20) as answer:
            answer = json.load(answer)
    except urllib.error.HTTPError as error:
        return {"error": Local(f"HTTP {error.code}")}
    except (OSError, ValueError, http.client.HTTPException) as error:
        return {"error": Local(f"network or answer error ({type(error).__name__})")}
    return answer if isinstance(answer, dict) else {"error": Local("answer is not an object")}


# --- keeping personal values off the screen ---------------------------------

def scrub(text):
    return " ".join(word if word.lower() in WORDS else "_"
                    for word in re.findall(r"\w+", str(text)))[:200]


def refusal(error):
    if isinstance(error, Local):
        return f"failed: {error}"
    held = error if isinstance(error, dict) else {"message": error}
    code = held.get("code")
    return f"refused (code {code if isinstance(code, int) else None}): {scrub(held.get('message'))}"


def fields(value):
    """Schema names only. Never give it a map keyed by profile id."""
    if not isinstance(value, dict):
        return "none"
    return sorted(k if re.fullmatch(r"[A-Za-z_]{1,30}", k) else "<odd key>" for k in value)


def yes(flag):
    return "yes" if flag else "no"


def kind(entry, field):
    if field not in entry:
        return "absent"
    value = entry[field]
    return "null" if value is None else type(value).__name__


def shown(entry, field):
    """A flag or a limit: its value if it is a number, else only its type."""
    value = entry.get(field)
    return value if isinstance(value, int) else kind(entry, field)


# --- reading ----------------------------------------------------------------

def read(method, key, label, **body):
    answer = request(method, {"authKey": key, **body})
    if answer.get("error") or answer.get("result") is None:
        print(f"{label}: {method} {refusal(answer.get('error'))}")
        return None
    return answer["result"]


def get_user(key, label):
    result = read("getUser", key, label, type="GetUser")
    return result if isinstance(result, dict) else None


def profile_map(user):
    held = ((user or {}).get("premiumPrefs") or {}).get("userProfiles") or {}
    return {k: v if isinstance(v, dict) else {} for k, v in held.items()}


def holdings(key, label):
    """(library ids, document count, Addon addresses); None where refused."""
    index = read("datastoreMeta", key, label, collection="libraryItem")
    items = read("datastoreGet", key, label, collection="libraryItem", ids=[], all=True)
    addons = read("addonCollectionGet", key, label, type="AddonCollectionGet", update=False)
    ids = None if index is None else {str(row[0]) for row in index if row}
    urls = None
    if addons is not None:
        urls = [str(a.get("transportUrl")) for a in addons.get("addons") or []]
    print(f"{label}: library index {'?' if ids is None else len(ids)}, documents "
          f"{'?' if items is None else len(items)}, addons {'?' if urls is None else len(urls)}")
    return ids, None if urls is None else set(urls)


def overlap(label, what, base_name, base, mine):
    if base is None or mine is None:
        print(f"{label}: {what} overlap with {base_name}: unknown")
        return
    doubt = ""
    if not base or not mine:
        doubt = " (inconclusive: an empty side)"
    elif what == "addons" and base == mine:
        doubt = " (inconclusive: identical lists)"
    print(f"{label}: {what} shared with {base_name} {len(base & mine)}, only {base_name} "
          f"{len(base - mine)}, only {label.split()[-1]} {len(mine - base)}{doubt}")


# --- asking the owner -------------------------------------------------------

def line(prompt):
    try:
        # Keys pressed while waiting are not an answer to this question.
        termios.tcflush(sys.stdin, termios.TCIFLUSH)
        return input(prompt).strip().lower()
    except EOFError:
        return ""


def confirm(question):
    return line(f"{question} [s/N] ") in ("s", "sim")


def yes_no(question):
    """True, False, or None where the owner gave neither."""
    answer = line(f"{question} [s = sim / n = não / Enter = pular] ")
    return True if answer in ("s", "sim") else False if answer in ("n", "não", "nao") else None


def hidden(prompt):
    try:
        with warnings.catch_warnings():
            # Without a terminal getpass would echo what is typed: refuse instead.
            warnings.simplefilter("error", getpass.GetPassWarning)
            return getpass.getpass(prompt)
    except (EOFError, getpass.GetPassWarning):
        return ""


def ask_pin(who):
    print(f"\nPIN do {who}. Digite com cuidado: um PIN errado conta como tentativa.")
    for _ in range(3):
        pin = hidden("PIN (não aparece; Enter para pular): ")
        if not pin:
            return None
        if hidden("Repita o PIN: ") == pin:
            return pin
        print("Os dois não são iguais. Nada foi enviado.")
    return None


def wrong_pin(pin):
    """Same length, certainly different."""
    last = pin[-1]
    other = str((int(last) + 1) % 10) if last in "0123456789" else ("0" if last != "0" else "1")
    return pin[:-1] + other


def named(candidates, entries, what):
    """The profile whose name the owner types; no name is ever printed."""
    print(f"\nDigite o NOME {what}")
    for _ in range(3):
        typed = hidden("Nome (não aparece; Enter para pular): ").strip().casefold()
        if not typed:
            return None
        found = [p for p in candidates
                 if str(entries[p].get("name", "")).strip().casefold() == typed]
        if len(found) == 1:
            return found[0]
        print("Não achei um único perfil com esse nome.")
    return None


# --- the run ----------------------------------------------------------------

def sign_in():
    made = request("link/create").get("result") or {}
    if not made.get("code"):
        print("Não consegui pedir o código de entrada. Confira a rede e tente de novo.")
        return None
    key = None
    # The code can give the key again while it lives, so it is only ever shown
    # on the terminal's alternate screen, which is thrown away.
    print("\033[?1049h\033[H", end="")
    try:
        print("Abra este endereço no navegador onde o Stremio está no perfil que você quer:")
        print(f"  {made.get('link')}   (código {made['code']})")
        print(f"Esperando até {WAIT_SECONDS // 60} minutos...", flush=True)
        started = time.monotonic()
        while not key and time.monotonic() - started < WAIT_SECONDS:
            time.sleep(EVERY_SECONDS)
            answer = request("link/read", query={"type": "Read", "code": made["code"]})
            key = (answer.get("result") or {}).get("authKey")
    finally:
        print("\033[?1049l", end="", flush=True)
    if not key:
        print("Ninguém aprovou o código a tempo.")
    return key


class Account:
    def __init__(self, key, user):
        self.original = key
        self.me = str(user.get("_id"))
        self.parent = str(user["parent_id"]) if user.get("parent_id") else None
        self.main = self.parent or self.me
        self.entries = profile_map(user)
        self.keys = {self.me: key}
        self.pins = {}
        self.proven = set()
        self.refused = set()
        self.guess_refused = False  # an empty PIN sent on the owner's word was refused
        self.tried = set()
        self.no_verdict = False  # the last call said nothing about its PIN
        self.label()

    def label(self):
        self.others = sorted((set(self.entries) | {self.me}) - {self.main})
        self.labels = {self.main: "main"}
        for n, profile in enumerate(self.others):
            self.labels[profile] = chr(ord("A") + n) if n < 26 else f"P{n}"

    def has_pin(self, target):
        """True or False only where the list says exactly that, else None."""
        value = self.entries.get(target, {}).get("hasPin")
        return value if isinstance(value, bool) else None

    def pin_for(self, target):
        """The PIN to send, "" for a profile without one, None to leave it alone."""
        if target in self.pins:
            return self.pins[target]
        name = self.labels[target]
        who = ("perfil PRINCIPAL" if target == self.main else
               "perfil em que o navegador está" if target == self.me else "perfil extra")
        has = self.has_pin(target)
        if has is None:
            print(f"\nhasPin absent for {name}")
            print("Se responder n, será enviado um PIN vazio para ele.")
            has = yes_no(f"O {who} ({name}) tem PIN?")
        pin = ask_pin(f"{who} ({name})") if has else "" if has is False else None
        self.pins[target] = pin
        return pin

    def authenticate(self, source, target, pin, label):
        """One call. Prints what came back and answers the new key, or None."""
        sent = self.keys[source]
        answer = request("premiumPrefs/authenticateProfile", {
            "type": "AuthenticateProfile", "authKey": sent, "profileId": target, "pin": pin})
        result = answer.get("result")
        error = answer.get("error")
        # An HTTP 4xx is the server refusing; other failures of ours are not.
        status = error if isinstance(error, Local) and error.startswith("HTTP 4") else None
        self.no_verdict = isinstance(error, Local) and not status
        if error or not isinstance(result, dict) or not result.get("authKey"):
            switch = status == "HTTP 403" and source != self.main
            print(f"{label}: {refusal(error)}"
                  f"{' (this key may not switch profiles)' if switch else ''}")
            return None
        user = result.get("user") if isinstance(result.get("user"), dict) else {}
        print(f"{label}: accepted; answer fields {fields(result)}; user fields {fields(user)}; "
              f"user is the asked profile: {yes(str(user.get('_id')) == target)}; "
              f"key differs from the one sent: {yes(result['authKey'] != sent)}")
        return result["authKey"]

    def enter(self, source, target, label):
        """Authenticate with the right PIN, once per pair."""
        if (source, target) in self.tried:
            return None
        if target in self.refused:
            print(f"{label}: skipped (this profile was refused earlier in this run)")
            return None
        pin = self.pin_for(target)
        if pin is None:
            print(f"{label}: skipped (no PIN given)")
            return None
        guess = pin == "" and self.has_pin(target) is None
        if guess and self.guess_refused and target not in self.proven:
            print(f"{label}: skipped (an empty PIN was already refused in this run)")
            return None
        self.tried.add((source, target))
        key = self.authenticate(source, target, pin, label)
        if key:
            self.proven.add(target)
            self.keys.setdefault(target, key)
        elif (pin or guess) and target not in self.proven and not self.no_verdict:
            # Perhaps mistyped: do not send it again, and add no wrong try after it.
            self.refused.add(target)
            self.guess_refused = self.guess_refused or guess
        return key

    def original_works(self):
        user = get_user(self.original, "6")
        return bool(user) and str(user.get("_id")) == self.me

    def entry_now(self, target):
        key = self.keys.get(self.main, self.original)
        return profile_map(get_user(key, "locked check")).get(target, {})


def question_1(account, user):
    entries = account.entries
    print(f"1 user fields {fields(user)}")
    limits = {**(user.get("premiumPrefs") or {}), **user}
    print(f"1 userProfiles: {len(entries)}; maxProfiles {shown(limits, 'maxProfiles')}; "
          f"premiumMaxProfiles {shown(limits, 'premiumMaxProfiles')}; "
          f"features.profiles {shown(user.get('features') or {}, 'profiles')}")
    print(f"1 entry fields {sorted({f for e in entries.values() for f in fields(e)})}")
    with_pin = [account.has_pin(p) for p in entries]
    print(f"1 hasPin true: {with_pin.count(True)}, false: {with_pin.count(False)}, "
          f"absent or other: {with_pin.count(None)}")
    for field in ("locked", "canManageAddons"):
        print(f"1 {field} true: {sum(e.get(field) is True for e in entries.values())}")
    for field in ("avatar", "gravatar", "locked"):
        print(f"1 {field} types: {dict(collections.Counter(kind(e, field) for e in entries.values()))}")
    shapes = collections.Counter(
        "24 hex" if re.fullmatch(r"[0-9a-f]{24}", k) else f"other, length {len(k)}" for k in entries)
    print(f"1 map key shapes: {dict(shapes)}")
    print(f"1 signed-in user has parent_id: {yes(account.parent)}")
    print(f"1 main profile in the map, keyed by {'parent_id' if account.parent else 'its own _id'}: "
          f"{yes(account.main in entries)}")
    if account.parent:
        print(f"1 signed-in profile in the map, keyed by its _id: {yes(account.me in entries)}")


def pick(account):
    """(extra profile with a PIN, extra profile without one), neither the signed-in.
    Where hasPin is absent the owner is asked right after naming the profile,
    while they still know which one the letter stands for."""
    spare = [p for p in account.others if p != account.me and p in account.entries]
    sure = [p for p in spare if account.has_pin(p)]
    unknown = [p for p in spare if account.has_pin(p) is None]
    with_pin = plain = None
    if len(sure) == 1:
        with_pin = sure[0]
    elif sure or unknown:
        with_pin = named(sure or unknown, account.entries,
                         "do perfil extra COM PIN que vamos testar")
    if with_pin and account.has_pin(with_pin) is None and account.pin_for(with_pin) == "":
        with_pin, plain = None, with_pin  # the owner says it has none
    plain = next((p for p in spare if account.has_pin(p) is False), plain)
    rest = [p for p in unknown if p not in (with_pin, plain)]
    if not plain and rest:
        plain = named(rest, account.entries, "de um perfil extra SEM PIN")
        if plain:
            account.pin_for(plain)
    return with_pin, plain


def switching(account, with_pin, plain):
    """Questions 2 to 4 and 6, all with right PINs only."""
    labels = account.labels
    asked_twice = False
    if with_pin:
        name = labels[with_pin]
        print(f"2 {name} (PIN) locked before: {shown(account.entry_now(with_pin), 'locked')}")
        first = account.enter(account.me, with_pin, f"2 {name} right PIN")
        print(f"6 original key still works after entering {name}: {yes(account.original_works())}")
        if first:
            again = account.authenticate(account.me, with_pin, account.pins[with_pin],
                                         f"2 {name} right PIN again")
            if not again and not account.no_verdict:
                account.refused.add(with_pin)
            if again:
                print(f"2 asking twice gives the same key: {yes(first == again)}")
                asked_twice = True
    else:
        print("2 no other extra profile with a PIN to test")
    if plain:
        name = labels[plain]
        first = account.enter(account.me, plain, f"2 {name} (no PIN) with \"\"")
        if (account.pins.get(plain) == "" and plain not in account.refused
                and (first or account.has_pin(plain) is False)):
            null = account.authenticate(account.me, plain, None, f"2 {name} (no PIN) with null")
            if null:
                account.keys.setdefault(plain, null)
            if first and not asked_twice:
                again = account.authenticate(account.me, plain, "",
                                             f"2 {name} (no PIN) with \"\" again")
                if again:
                    print(f"2 asking twice gives the same key: {yes(first == again)}")
    else:
        print("2 no other extra profile without a PIN to test")
    if not account.parent:
        # Before any profile key tries it, so a refusal there is about the key, not the PIN.
        account.enter(account.me, account.main, "4 with main's own key, enter main")

    print()
    base_key = account.keys.get(account.main)
    base_name = "main" if base_key else labels[account.me]
    if not base_key:
        print("3 no key for main: comparing with the signed-in profile instead")
    base_ids, base_addons = holdings(base_key or account.original, f"3 {base_name}")
    for profile, held in list(account.keys.items()):
        if profile == (account.main if base_key else account.me):
            continue
        label = f"3 {labels[profile]}"
        own = get_user(held, label)
        if own is not None:
            print(f"{label}: getUser works; parent_id is main's _id: "
                  f"{yes(str(own.get('parent_id')) == account.main)}; userProfiles listed: "
                  f"{len(profile_map(own))}")
        ids, addons = holdings(held, label)
        overlap(label, "library", base_name, base_ids, ids)
        overlap(label, "addons", base_name, base_addons, addons)

    print()
    wanted = list(dict.fromkeys(p for p in (account.main, account.me, with_pin, plain) if p))
    for source in [p for p in wanted if p in account.keys and p != account.me]:
        for target in wanted:
            if target != source:
                account.enter(source, target,
                              f"4 with {labels[source]}'s key, enter {labels[target]}")
    print(f"6 original key still works at the end: {yes(account.original_works())}")


def bad_tries(account, target):
    """The last step: one wrong and one empty PIN, then the right one again."""
    proven = target in account.proven and account.pins.get(target)
    if not proven or target == account.main:
        print("2 wrong and empty PIN: not tried (no extra profile accepted its right PIN)")
        return
    if account.refused:
        print("2 wrong and empty PIN: not tried (a PIN was already refused in this run)")
        return
    before = account.entry_now(target)
    if before.get("locked"):
        print("2 wrong and empty PIN: not tried (the profile already shows locked)")
        return
    name, pin = account.labels[target], account.pins[target]
    print(f"\nÚltimo teste, opcional, no perfil extra {name}: UM PIN errado e UMA vez sem PIN.")
    print("ATENÇÃO: o Stremio pode BLOQUEAR o perfil depois de tentativas erradas, e este")
    print("script não sabe desbloquear. Na dúvida, responda Não (Enter).")
    if not confirm("Fazer o teste?"):
        print("2 wrong and empty PIN: not tried (owner said no)")
        return
    if named([target], account.entries, "do perfil que corre esse risco, para confirmar") != target:
        print("2 wrong and empty PIN: not tried (the name was not confirmed)")
        return
    account.authenticate(account.me, target, wrong_pin(pin), f"2 {name} WRONG PIN")
    account.authenticate(account.me, target, "", f"2 {name} empty PIN")
    middle = account.entry_now(target)
    account.authenticate(account.me, target, pin, f"2 {name} right PIN after the bad tries")
    after = account.entry_now(target)
    changed = "unknown (no locked field)"
    if any("locked" in entry for entry in (before, middle, after)):
        changed = yes(not before.get("locked") == middle.get("locked") == after.get("locked"))
    print(f"2 {name} locked after bad tries: {shown(middle, 'locked')}, after the right one: "
          f"{shown(after, 'locked')}; changed: {changed}")


def run():
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        print("Rode num terminal, sem redirecionar a saída (sem | nem >).")
        return
    print("Este script só LÊ a conta. Ele mostra contagens e sim/não, nunca nomes ou PINs.")
    print("Antes de começar: salve um Título DIFERENTE na Biblioteca de cada perfil.\n")
    key = sign_in()
    if not key:
        return
    on_main = None
    for _ in range(3):
        on_main = yes_no("O navegador que aprovou está no perfil PRINCIPAL?")
        if on_main is not None:
            break
    user = get_user(key, "1")
    if user is None:
        return
    account = Account(key, user)
    if account.parent:
        print("\n*** 5 SIGNED IN ON AN ADDITIONAL PROFILE (parent_id present), not the main one. ***")
    else:
        print("\n5 signed in on the main profile (no parent_id)")
    question_1(account, user)
    if on_main is None or on_main == bool(account.parent):
        said = {True: "main", False: "an extra profile", None: "no answer"}[on_main]
        print(f"5 STOPPED before any PIN: owner said {said}, parent_id "
              f"{'present' if account.parent else 'absent'}")
        return
    if account.parent:
        main_key = account.enter(account.me, account.main, "5 enter main with this profile's key")
        if main_key:
            listed = profile_map(get_user(main_key, "5"))
            print(f"5 userProfiles listed with main's key: {len(listed)}")
            account.entries.update(listed)
            account.label()
    elif not account.others:
        print(f"1 getUser listed no other profile (userProfiles listed: {len(account.entries)})")
        print("\nO getUser não listou outros perfis. Se a conta só tem um, crie outro (de")
        print("preferência dois: um com PIN e um sem) em web.stremio.com e rode de novo.")
        return
    print(f"5 signed-in profile: {account.labels[account.me]}; other profiles listed: "
          f"{len([p for p in account.entries if p != account.me])}")
    with_pin, plain = pick(account)
    switching(account, with_pin, plain)
    bad_tries(account, with_pin)
    if not account.parent:
        print("\nSegunda rodada: só se a página do código deixar escolher um perfil ADICIONAL.")
        print("Se ela não oferecer essa escolha, a segunda rodada não é necessária. Se oferecer,")
        print("rode o mesmo comando e responda n à pergunta sobre o principal.")


def main():
    try:
        run()
    except KeyboardInterrupt:
        print("\nInterrompido por você.")
    except BaseException as error:  # no traceback: it could carry a value
        print(f"\nErro inesperado: {type(error).__name__}")
    print("\nA saída acima foi feita para ser colada: sem chave, PIN, e-mail, nome ou id.")
    print("Dê uma olhada nela antes de colar.")


if __name__ == "__main__":
    main()
