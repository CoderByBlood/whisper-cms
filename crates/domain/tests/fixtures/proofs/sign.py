"""Signs messages as the services do, without any code of WhisperCMS.

    python3 sign.py > signed.json

It follows the documentation of each service, which research.md R8 of specs/027-plugin-endpoints names.
The secrets are made up for this file, and in two parts so that no scanner takes them for real ones.
"""

import base64
import hashlib
import hmac
import json

TIME = 1766484000
STANDARD_KEY = bytes(range(32))
MESSAGES = [b"", b'{"id":"evt_1","paid":true}', "Größe: 1 €\n".encode(), bytes(range(256))]


def mac(key: bytes, text: bytes) -> bytes:
    return hmac.new(key, text, hashlib.sha256).digest()


def b64(data: bytes) -> str:
    return base64.b64encode(data).decode()


def signed(form: str, secret: str, message: bytes):
    key = secret.encode()
    time = str(TIME)
    if form == "github":
        return [["X-Hub-Signature-256", "sha256=" + mac(key, message).hex()]]
    if form == "forgejo":
        return [["X-Forgejo-Signature", mac(key, message).hex()]]
    if form == "stripe":
        signature = mac(key, time.encode() + b"." + message).hex()
        return [["Stripe-Signature", f"t={time},v1={signature},v0={'0' * 64}"]]
    if form == "shopify":
        return [["X-Shopify-Hmac-Sha256", b64(mac(key, message))]]
    if form == "slack":
        signature = mac(key, b"v0:" + time.encode() + b":" + message).hex()
        return [["X-Slack-Request-Timestamp", time], ["X-Slack-Signature", "v0=" + signature]]
    signature = b64(mac(STANDARD_KEY, b"msg_1." + time.encode() + b"." + message))
    return [
        ["webhook-id", "msg_1"],
        ["webhook-timestamp", time],
        ["webhook-signature", "v1," + signature],
    ]


SECRETS = {
    "github": "a secret of GitHub",
    "forgejo": "a secret of Forgejo",
    "stripe": "whsec_made_up_for_stripe",
    "shopify": "shpss_made_up",
    "slack": "8f742231b10e8888abcd99yyyzzz85a5",
    "standard-webhooks": "whsec_" + b64(STANDARD_KEY),
}

print(
    json.dumps(
        [
            {
                "form": form,
                "secret": [secret[:6], secret[6:]],
                "time": TIME,
                "message": b64(message),
                "headers": signed(form, secret, message),
            }
            for form, secret in SECRETS.items()
            for message in MESSAGES
        ],
        indent=1,
    )
)
