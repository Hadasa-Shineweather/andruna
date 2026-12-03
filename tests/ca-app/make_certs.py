"""Makes the test certificates of tests/ca-app with the openssl command:
a test root CA (root.der, which crates/andruna-sysd/tests/ca_store.rs and
ca_store_app.rs add to a test certificate store) and a server certificate
for localhost signed by it, whose certificate and private key go into
src/java/org/andruna/ca/Keys.java for the app's own TLS server. Test
material only: the key is public and the root is trusted only inside
tests. The files are committed; rerun only to replace them.

usage: python tests/ca-app/make_certs.py
"""

import base64
import os
import subprocess
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
DAYS = "36500"


def run(*args, cwd):
    subprocess.run(list(args), check=True, cwd=cwd)


def main():
    with tempfile.TemporaryDirectory(dir=os.path.join(HERE, "..", "..", "out")
                                     if os.path.isdir(os.path.join(HERE, "..", "..", "out"))
                                     else None) as t:
        with open(os.path.join(t, "root.ext"), "w") as f:
            f.write("basicConstraints=critical,CA:TRUE\n"
                    "keyUsage=critical,keyCertSign,cRLSign\n"
                    "subjectKeyIdentifier=hash\n")
        with open(os.path.join(t, "server.ext"), "w") as f:
            f.write("basicConstraints=critical,CA:FALSE\n"
                    "keyUsage=critical,digitalSignature\n"
                    "extendedKeyUsage=serverAuth\n"
                    "subjectAltName=DNS:localhost,IP:127.0.0.1\n"
                    "authorityKeyIdentifier=keyid\n")
        run("openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout",
            "-out", "root.key", cwd=t)
        run("openssl", "req", "-new", "-x509", "-key", "root.key", "-sha256", "-days", DAYS,
            "-subj", "/O=Andruna Tests/CN=Andruna Test Root CA", "-extensions", "v3",
            "-config", os.devnull, "-addext", "basicConstraints=critical,CA:TRUE",
            "-addext", "keyUsage=critical,keyCertSign,cRLSign",
            "-out", "root.pem", cwd=t)
        run("openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout",
            "-out", "server.key", cwd=t)
        run("openssl", "req", "-new", "-key", "server.key", "-subj",
            "/O=Andruna Tests/CN=localhost", "-config", os.devnull, "-out", "server.csr", cwd=t)
        run("openssl", "x509", "-req", "-in", "server.csr", "-CA", "root.pem", "-CAkey",
            "root.key", "-CAcreateserial", "-days", DAYS, "-sha256", "-extfile", "server.ext",
            "-out", "server.pem", cwd=t)
        run("openssl", "x509", "-in", "root.pem", "-outform", "DER", "-out", "root.der", cwd=t)
        run("openssl", "x509", "-in", "server.pem", "-outform", "DER", "-out", "server.der",
            cwd=t)
        run("openssl", "pkcs8", "-topk8", "-nocrypt", "-in", "server.key", "-outform", "DER",
            "-out", "server.p8", cwd=t)
        with open(os.path.join(t, "root.der"), "rb") as f:
            root = f.read()
        with open(os.path.join(t, "server.der"), "rb") as f:
            cert = base64.b64encode(f.read()).decode()
        with open(os.path.join(t, "server.p8"), "rb") as f:
            key = base64.b64encode(f.read()).decode()
    with open(os.path.join(HERE, "root.der"), "wb") as f:
        f.write(root)
    java = os.path.join(HERE, "src", "java", "org", "andruna", "ca", "Keys.java")
    with open(java, "w", newline="\n") as f:
        f.write("package org.andruna.ca;\n\n"
                "/** Written by tests/ca-app/make_certs.py: test material only. */\n"
                "final class Keys {\n"
                "    /** The server certificate for localhost (DER, base64). */\n"
                f"    static final String SERVER_CERT = \"{cert}\";\n"
                "    /** Its EC private key (PKCS#8 DER, base64). */\n"
                f"    static final String SERVER_KEY = \"{key}\";\n\n"
                "    private Keys() {}\n"
                "}\n")


if __name__ == "__main__":
    main()
