#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
[ "${MINECRAFT_EULA:-}" = true ] || { echo "set MINECRAFT_EULA=true" >&2; exit 3; }
port=${CHAT_SESSION_PORT:-25873}
name=chatsigner
hosts=(api.minecraftservices.com discovery.minecraftservices.com sessionserver.mojang.com api.mojang.com)
jar=$("$root/tools/vanilla-server/run.sh" fetch)
work="$out/server" keys="$out/keys"
rm -rf "$work" "$keys"; mkdir -p "$work" "$keys"; cp "$jar" "$work/"

for key in services:4096 services-second:2048 profile:2048 nobody:2048; do
    openssl genrsa -out "$keys/${key%:*}.pem" "${key#*:}" 2>/dev/null
    openssl rsa -in "$keys/${key%:*}.pem" -pubout -outform DER -out "$keys/${key%:*}.der" 2>/dev/null
done
names=$(printf ',DNS:%s' "${hosts[@]}")
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=services -addext "subjectAltName=${names:1}" \
    -keyout "$keys/tls.pem" -out "$keys/tls.crt" 2>/dev/null
keytool -importcert -noprompt -alias services -file "$keys/tls.crt" -keystore "$keys/trust.p12" \
    -storetype PKCS12 -storepass changeit 2>/dev/null
curl -fsS -o "$out/discovery.json" https://discovery.minecraftservices.com/minecraft/client
printf '127.0.0.1 %s\n' localhost "${hosts[@]}" >"$out/hosts"
python3 -I "$here/services.py" "$out/discovery.json" "$keys/tls.crt" "$keys/tls.pem" \
    "$keys/services.der" "$keys/services-second.der" 2>"$out/services.log" & services=$!
trap 'kill $services ${server:-} ${holder:-} 2>/dev/null || true' EXIT
sleep 1
kill -0 $services 2>/dev/null || { cat "$out/services.log" >&2; exit 1; }

cd "$work"
echo eula=true >eula.txt
cat >server.properties <<P
online-mode=false
white-list=false
network-compression-threshold=-1
server-ip=127.0.0.1
server-port=$port
level-type=minecraft\:flat
generate-structures=false
view-distance=2
simulation-distance=2
P
mkfifo in
sleep 100000 >in & holder=$!
java -Xmx2G -Djdk.net.hosts.file="$out/hosts" -Djavax.net.ssl.trustStore="$keys/trust.p12" \
    -Djavax.net.ssl.trustStorePassword=changeit -jar server.jar nogui <in >server.log 2>&1 & server=$!
until grep -q "Done (" server.log; do
    kill -0 $server 2>/dev/null || { echo "the server stopped" >&2; exit 1; }
    sleep 1
done
grep -q "GET /publickeys" "$out/services.log" || { echo "the server did not ask for the services keys" >&2; exit 1; }

python3 -I "$here/cases.py" "$keys" $name >"$out/cases.jsonl"
python3 -I "$here/../chat-command-checks/client.py" 127.0.0.1 "$port" $name sessions "$out/cases.jsonl" \
    >"$out/sessions.jsonl"
echo stop >in; sleep 3
