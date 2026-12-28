"""Signs notices as the hosts of repositories do, without any code of WhisperCMS.

    python3 notices.py > notices.json

It follows the documentation of each host, which research.md R12 of specs/039-live-content-updates names. The
secrets are made up for this file, and in two parts so that no scanner takes them for real ones.
"""

import base64
import hashlib
import hmac
import json

TIME = "1766484000"
SECRET = "0123456789abcdef0123456789abcdef"
TOKEN = "whsec_" + base64.b64encode(bytes(range(32))).decode()
MESSAGES = [b"", b'{"ref":"refs/heads/main"}', "Größe: 1 €\n".encode()]


def mac(key: bytes, text: bytes) -> bytes:
    return hmac.new(key, text, hashlib.sha256).digest()


def github(message: bytes):
    return [["X-Hub-Signature-256", "sha256=" + mac(SECRET.encode(), message).hex()]]


def forgejo(message: bytes):
    return [["X-Forgejo-Signature", mac(SECRET.encode(), message).hex()]]


def gitlab_token(_: bytes):
    return [["X-Gitlab-Token", SECRET]]


def gitlab_signed(message: bytes):
    key = base64.b64decode(TOKEN.removeprefix("whsec_"))
    signature = mac(key, b"msg_1." + TIME.encode() + b"." + message)
    return [
        ["webhook-id", "msg_1"],
        ["webhook-timestamp", TIME],
        ["webhook-signature", "v1," + base64.b64encode(signature).decode()],
    ]


SENDERS = [
    ("github", SECRET, github),
    ("gitlab", SECRET, gitlab_token),
    ("gitlab", TOKEN, gitlab_signed),
    ("forgejo", SECRET, forgejo),
]

print(
    json.dumps(
        [
            {
                "from": sender,
                "secret": [secret[:6], secret[6:]],
                "message": base64.b64encode(message).decode(),
                "headers": sign(message),
            }
            for sender, secret, sign in SENDERS
            for message in MESSAGES
        ],
        indent=1,
    )
)
