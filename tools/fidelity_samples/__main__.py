"""Writes made-up everyday documents to compare RustyOffice with LibreOffice (tools/fidelity.py).

  python3 tools/fidelity_samples OUT_DIR [--variants]

Reports, contracts, minutes, theses, invoices, CVs, class notes, menus, calendars, payslips, letters, leaflets, budgets, lists, workbooks and presentations in OOXML and flat ODF, with
the standard library only. --variants also asks LibreOffice (throwaway profile) for the same
documents in the other formats it writes: ODT, DOC, RTF, ODS, XLS, ODP, PPT and OOXML.
"""
import os
import shutil
import subprocess
import sys

sys.path[:0] = [os.path.dirname(os.path.dirname(os.path.abspath(__file__)))]
sys.dont_write_bytecode = True
import calc  # noqa: E402
import daily  # noqa: E402
import everyday  # noqa: E402
import everyday_odf  # noqa: E402
import fidelity  # noqa: E402
import impress  # noqa: E402
import opendocument  # noqa: E402
import rare  # noqa: E402
import rare_sheets  # noqa: E402
import slides  # noqa: E402
import writer  # noqa: E402

VARIANTS = {"docx": ["odt", "doc", "rtf"], "fodt": ["odt", "docx"], "xlsx": ["ods", "xls"], "fods": ["ods", "xlsx"],
            "pptx": ["odp", "ppt"], "fodp": ["odp", "pptx"], "ods": ["xlsx"]}


def main():
    a = [x for x in sys.argv[1:] if x != "--variants"]
    if len(a) != 1:
        sys.exit(__doc__)
    d = os.path.abspath(a[0])
    os.makedirs(d, exist_ok=True)
    for m in (writer, calc, impress, slides, opendocument, everyday, everyday_odf, daily, rare, rare_sheets):
        m.write(d)
    if "--variants" in sys.argv:
        profile = os.path.join(d, "profile")
        # With the fonts of the comparison: LibreOffice saves the heights of rows and tables it measured.
        env = fidelity.environment(profile)
        for source, targets in VARIANTS.items():
            files = sorted(os.path.join(d, f) for f in os.listdir(d) if f.endswith("." + source) and "-from-" not in f)
            for t in targets if files else []:
                out = os.path.join(d, f"{source}-{t}")
                subprocess.run(["soffice", f"-env:UserInstallation=file://{profile}/user", "--headless", "--convert-to", t, "--outdir", out, *files],
                               env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=300)
                # Flat names, so that a list of files says what each one is.
                for f in sorted(os.listdir(out)) if os.path.isdir(out) else []:
                    b, e = os.path.splitext(f)
                    os.replace(os.path.join(out, f), os.path.join(d, f"{b}-from-{source}{e}"))
                shutil.rmtree(out, ignore_errors=True)
        shutil.rmtree(profile, ignore_errors=True)
    print(len(os.listdir(d)), "files")


if __name__ == "__main__":
    main()
