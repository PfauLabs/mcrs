import base64
import hashlib
import json
import struct
import subprocess
import sys
import time
import uuid

keys, name = sys.argv[1:]
player = uuid.UUID(bytes=hashlib.md5(('OfflinePlayer:' + name).encode()).digest(), version=3)
other_player = uuid.UUID(int=player.int ^ 1)
expires_at = (int(time.time()) + 24 * 3600) * 1000


def der(key):
    return open(f'{keys}/{key}.der', 'rb').read()


def text(data):
    return base64.b64encode(data).decode()


def signature(payload, key='services', digest='sha1'):
    return subprocess.run(['openssl', 'dgst', '-' + digest, '-sign', f'{keys}/{key}.pem'],
                          input=payload, capture_output=True, check=True).stdout


def payload(player=player, expires_at=expires_at, key='profile'):
    return player.bytes + struct.pack('>q', expires_at) + der(key)


expiry = struct.pack('>q', expires_at)
CASES = [
    ('as-specified', signature(payload())),
    ('second-services-key', signature(payload(), key='services-second')),
    ('key-of-nobody', signature(payload(), key='nobody')),
    ('another-player', signature(payload(player=other_player))),
    ('another-expiry', signature(payload(expires_at=expires_at + 1))),
    ('another-profile-key', signature(payload(key='nobody'))),
    ('sha256', signature(payload(), digest='sha256')),
    ('expiry-before-player', signature(expiry + player.bytes + der('profile'))),
    ('key-before-expiry', signature(player.bytes + der('profile') + expiry)),
    ('little-endian-expiry', signature(player.bytes + expiry[::-1] + der('profile'))),
    ('key-with-length', signature(player.bytes + expiry + b'\xa6\x02' + der('profile'))),
]
for case, key_signature in CASES:
    print(json.dumps({
        'case': case,
        'services_keys': [text(der('services')), text(der('services-second'))],
        'player': str(player),
        'expires_at': expires_at,
        'public_key': text(der('profile')),
        'key_signature': text(key_signature),
    }))
