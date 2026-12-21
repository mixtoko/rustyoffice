#!/usr/bin/env python3
"""Converts documents with LibreOffice through UNO, opening and saving with passwords.

Usage: lo_password.py PROFILE_DIR JOBS_JSON [ODF_VERSION]
ODF_VERSION sets /org.openoffice.Office.Common/Save/ODF/DefaultVersion (4 = ODF 1.2, 10 = 1.3)
in the throwaway profile before converting.
JOBS_JSON is a list of {"in": path, "out": path, "filter": name, "load": pw?, "save": pw?,
"modify": bool?}. With "modify", the password to modify LibreOffice read in the file goes on to
the new one, and its line ends with whether it is recommended read-only.
Prints one line per job: "ok OUT" or "error IN: message". Headless, throwaway profile.
"""
import json, os, subprocess, sys, time, uuid
import uno
from com.sun.star.beans import PropertyValue


def prop(n, v):
    p = PropertyValue()
    p.Name, p.Value = n, v
    return p


def main():
    profile, jobs = sys.argv[1], json.loads(sys.argv[2])
    pipe = "rustyoffice" + uuid.uuid4().hex[:8]
    lo = subprocess.Popen(["soffice", f"-env:UserInstallation=file://{os.path.abspath(profile)}", "--headless", "--invisible",
                           "--norestore", "--nologo", f"--accept=pipe,name={pipe};urp;"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        local = uno.getComponentContext()
        resolver = local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", local)
        for _ in range(120):
            try:
                ctx = resolver.resolve(f"uno:pipe,name={pipe};urp;StarOffice.ComponentContext")
                break
            except Exception:
                time.sleep(0.5)
        else:
            sys.exit("LibreOffice did not start")
        desktop = ctx.ServiceManager.createInstanceWithContext("com.sun.star.frame.Desktop", ctx)
        if len(sys.argv) > 3:
            cp = ctx.ServiceManager.createInstanceWithContext("com.sun.star.configuration.ConfigurationProvider", ctx)
            node = cp.createInstanceWithArguments("com.sun.star.configuration.ConfigurationUpdateAccess",
                                                  (prop("nodepath", "/org.openoffice.Office.Common/Save/ODF"),))
            node.setPropertyValue("DefaultVersion", uno.Any("short", int(sys.argv[3])))
            node.commitChanges()
        for j in jobs:
            try:
                args = [prop("Hidden", True), prop("ReadOnly", False)]
                if j.get("load") is not None:
                    args.append(prop("Password", j["load"]))
                doc = desktop.loadComponentFromURL(uno.systemPathToFileUrl(os.path.abspath(j["in"])), "_blank", 0, tuple(args))
                if doc is None:
                    print(f"error {j['in']}: not loaded")
                    continue
                out = [prop("FilterName", j["filter"]), prop("Overwrite", True)]
                if j.get("save"):
                    out.append(prop("Password", j["save"]))
                note = ""
                if j.get("modify"):
                    settings = doc.createInstance("com.sun.star.document.Settings")
                    info = settings.getPropertyValue("ModifyPasswordInfo")
                    out.append(prop("ModifyPasswordInfo", uno.Any("[]com.sun.star.beans.PropertyValue", info)))
                    note = " " + str(settings.getPropertyValue("LoadReadonly"))
                doc.storeToURL(uno.systemPathToFileUrl(os.path.abspath(j["out"])), tuple(out))
                doc.close(True)
                print(f"ok {j['out']}{note}")
            except Exception as e:
                print(f"error {j['in']}: {e}")
        try:
            desktop.terminate()
        except Exception:
            pass
    finally:
        try:
            lo.wait(timeout=20)
        except subprocess.TimeoutExpired:
            lo.kill()


main()
