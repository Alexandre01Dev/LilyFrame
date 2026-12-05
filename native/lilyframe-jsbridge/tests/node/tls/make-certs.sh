#!/bin/bash
# The certificates the TLS cases use, made fresh by run.sh into tls/build/ (a few seconds; nothing secret is
# committed, and nothing expires in the repository): a CA, leaves it signed for localhost/127.0.0.1 (RSA, and EC with
# its key as SEC1), a client certificate, a self-signed one, one for another name, one that has expired.
#   bash tests/node/tls/make-certs.sh [dir]
# Apple's TLS policy (macOS 10.15 and later) wants a server certificate to name its host in subjectAltName, to carry
# the serverAuth extended key usage, and to be valid for at most 825 days: these are made so.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here/build}
openssl=${OPENSSL:-$(command -v openssl)}
mkdir -p "$out"
# A UTC time n days back, as openssl's -not_before/-not_after take it: BSD date (macOS) or GNU date (Linux).
days_ago() { date -u -v-"$1"d +%Y%m%d%H%M%SZ 2>/dev/null || date -u -d "$1 days ago" +%Y%m%d%H%M%SZ; }
cd "$out"
q() { "$openssl" "$@" >/dev/null 2>&1; }
leaf_ext() {
  cat <<CFG
basicConstraints=critical,CA:FALSE
keyUsage=critical,digitalSignature,keyEncipherment
extendedKeyUsage=$1
subjectAltName=$2
CFG
}
q req -x509 -newkey rsa:2048 -nodes -keyout ca-key.pem -out ca.pem -days 30 -subj "/C=FR/O=LilyFrame tests/CN=LilyFrame Test CA" \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign"
sign() { # name, key options, subject, eku, san, [days]
  local name=$1 days=${6:-30}
  if [ "$2" = ec ]; then
    q ecparam -name prime256v1 -genkey -noout -out "$name-key.pem"
  else
    q genrsa -traditional -out "$name-key.pem" 2048 || q genrsa -out "$name-key.pem" 2048
  fi
  q req -new -key "$name-key.pem" -out "$name.csr" -subj "$3"
  leaf_ext "$4" "$5" >"$name.ext"
  if [ "$days" -lt 0 ]; then
    # Expired: valid for a day, a week ago (x509 -days takes no negative; -not_before/-not_after where there).
    q x509 -req -in "$name.csr" -CA ca.pem -CAkey ca-key.pem -CAcreateserial -out "$name.pem" -extfile "$name.ext" \
      -not_before "$(days_ago 8)" -not_after "$(days_ago 7)"
  else
    q x509 -req -in "$name.csr" -CA ca.pem -CAkey ca-key.pem -CAcreateserial -out "$name.pem" -days "$days" -extfile "$name.ext"
  fi
  rm -f "$name.csr" "$name.ext"
}
sign localhost rsa "/O=LilyFrame tests/CN=localhost" serverAuth "DNS:localhost,IP:127.0.0.1,IP:::1"
sign localhost-ec ec "/O=LilyFrame tests/CN=localhost" serverAuth "DNS:localhost,IP:127.0.0.1"
sign other rsa "/O=LilyFrame tests/CN=other.example" serverAuth "DNS:other.example,DNS:*.other.example"
sign client rsa "/O=LilyFrame tests/CN=a client" clientAuth "DNS:client.test"
sign expired rsa "/O=LilyFrame tests/CN=localhost" serverAuth "DNS:localhost,IP:127.0.0.1" -1
# PKCS#8 for the RSA leaf too (what most tools write today): both are read.
q pkcs8 -topk8 -nocrypt -in localhost-key.pem -out localhost-key8.pem
q req -x509 -newkey rsa:2048 -nodes -keyout self-key.pem -out self.pem -days 30 -subj "/O=LilyFrame tests/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1" -addext "extendedKeyUsage=serverAuth"
rm -f ca.srl
[ -s expired.pem ] || { echo "make-certs: the expired certificate was not made (openssl too old for -not_after?)" >&2; exit 1; }
