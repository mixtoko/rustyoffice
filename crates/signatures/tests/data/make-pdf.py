#!/usr/bin/env python3
# TEST MATERIAL ONLY: PDF files signed by other programs with the throwaway keys of make.sh,
# for the tests of the PDF signatures. Regenerate with `python3 make-pdf.py` (needs OpenSSL 3,
# and poppler's pdfsig with the NSS tools for the poppler files, which are kept if missing).
#
# openssl-*.pdf: a small handmade PDF with a signature dictionary whose /ByteRange is filled
# in by hand and whose /Contents is made by `openssl cms`:
#   openssl-detached.pdf  adbe.pkcs7.detached, RSA, SHA-256, signed attributes by OpenSSL
#   openssl-ec.pdf        adbe.pkcs7.detached, ECDSA P-256
#   openssl-sha1.pdf      adbe.pkcs7.sha1: the SHA-1 of the bytes inside the CMS (weak)
# poppler-*.pdf: the same unsigned PDF signed by pdfsig (adbe.pkcs7.detached and
# ETSI.CAdES.detached), and the LibreOffice drawing of crates/pdf_import signed by pdfsig.
# ghostscript.pdf: the same LibreOffice drawing through Ghostscript, unsigned: its objects are
# in object streams and its cross-reference is a stream. Made with
#   gs -q -dBATCH -dNOPAUSE -sDEVICE=pdfwrite -dCompatibilityLevel=1.7 -o ghostscript.pdf libreoffice-draw.pdf
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "..", "..", "pdf_import", "tests", "fixtures")


def assemble(objects, root=1):
    b = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    offs = []
    for i, o in enumerate(objects):
        offs.append(len(b))
        b += b"%d 0 obj\n" % (i + 1) + o + b"\nendobj\n"
    x = len(b)
    b += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    for o in offs:
        b += b"%010d 00000 n \n" % o
    b += b"trailer\n<</Size %d/Root %d 0 R>>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, root, x)
    return bytes(b)


CONTENT = b"BT /F1 24 Tf 72 700 Td (Firmado) Tj ET"
PAGE = [
    b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>",
    b"<</Type/Page/Parent 2 0 R/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R/Annots[6 0 R]>>",
    b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>",
    b"<</Length %d>>\nstream\n" % len(CONTENT) + CONTENT + b"\nendstream",
]


def unsigned():
    return assemble([b"<</Type/Catalog/Pages 2 0 R>>"] + PAGE[:1] + [PAGE[1].replace(b"/Annots[6 0 R]", b"")] + PAGE[2:])


def signed_by_openssl(t, sub_filter, cert, key, extra, sha1):
    reserve = 3072
    sig = (b"<</Type/Sig/Filter/Adobe.PPKLite/SubFilter/" + sub_filter + b"/M(D:20261222120000+01'00')/Reason(Prueba)"
           b"/ByteRange[0 0000000000 0000000000 0000000000]/Contents<" + b"0" * (2 * reserve) + b">>>")
    objs = [b"<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[6 0 R]/SigFlags 3>>>>"] + PAGE + [
        b"<</Type/Annot/Subtype/Widget/FT/Sig/T(Firma1)/V 7 0 R/Rect[0 0 0 0]/F 132/P 3 0 R>>", sig]
    b = bytearray(assemble(objs))
    a = b.index(b"/Contents<") + len(b"/Contents")
    z = a + 2 + 2 * reserve
    r = b"%010d %010d %010d" % (a, z, len(b) - z)
    i = b.index(b"0000000000 0000000000 0000000000")
    b[i:i + len(r)] = r
    tbs = bytes(b[:a] + b[z:])
    data = os.path.join(t, "tbs.bin")
    with open(data, "wb") as f:
        f.write(hashlib.sha1(tbs).digest() if sha1 else tbs)
    out = os.path.join(t, "sig.der")
    cmd = ["openssl", "cms", "-sign", "-binary", "-in", data, "-signer", os.path.join(HERE, cert), "-inkey",
           os.path.join(HERE, key), "-outform", "DER", "-out", out, "-md", "sha1" if sha1 else "sha256"] + extra
    if sha1:
        cmd.append("-nodetach")
    subprocess.run(cmd, check=True)
    der = open(out, "rb").read()
    assert len(der) <= reserve
    h = der.hex().upper().encode()
    b[a + 1:a + 1 + len(h)] = h
    return bytes(b)


def main():
    t = tempfile.mkdtemp()
    try:
        cases = [
            ("openssl-detached.pdf", b"adbe.pkcs7.detached", "user.pem", "user.key", ["-certfile", os.path.join(HERE, "ca.pem")], False),
            ("openssl-ec.pdf", b"adbe.pkcs7.detached", "ec.pem", "ec.key", [], False),
            ("openssl-sha1.pdf", b"adbe.pkcs7.sha1", "user.pem", "user.key", ["-certfile", os.path.join(HERE, "ca.pem")], True),
        ]
        for name, sf, cert, key, extra, sha1 in cases:
            with open(os.path.join(HERE, name), "wb") as f:
                f.write(signed_by_openssl(t, sf, cert, key, extra, sha1))
        if not (shutil.which("pdfsig") and shutil.which("certutil") and shutil.which("pk12util")):
            print("pdfsig or the NSS tools are missing: the poppler files are kept", file=sys.stderr)
            return
        nss = "sql:" + os.path.join(t, "nss")
        os.mkdir(os.path.join(t, "nss"))
        subprocess.run(["certutil", "-N", "-d", nss, "--empty-password"], check=True)
        subprocess.run(["pk12util", "-i", os.path.join(HERE, "user-aes.p12"), "-d", nss, "-W", "prueba"], check=True, capture_output=True)
        src = os.path.join(t, "unsigned.pdf")
        with open(src, "wb") as f:
            f.write(unsigned())
        for name, base, extra in [
            ("poppler-pkcs7.pdf", src, []),
            ("poppler-cades.pdf", src, ["-etsi-cades-b"]),
            ("poppler-libreoffice.pdf", os.path.join(FIXTURES, "libreoffice-draw.pdf"), ["-etsi-cades-b"]),
        ]:
            subprocess.run(["pdfsig", "-nssdir", nss, "-add-signature", "-nick", "Prueba", "-reason", "Prueba"] + extra +
                           [base, os.path.join(HERE, name)], check=True)
    finally:
        shutil.rmtree(t)


main()
