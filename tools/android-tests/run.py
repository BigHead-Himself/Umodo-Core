"""Runs test programs of this workspace on an Android device with the rights of an app, which are other ones than those of
`adb shell`: what an app may see, what it is told of, and what it may run.

    python run.py [-s <serial>] [--keep] [--at own,shared,outer] [--env "SEED=2 MORE=1"] <crate>:<test> [<crate>:<test> …]

<test> is the name of a file in tests/, "lib" for the tests in src/, or "ex-<name>" for an example.
--at: where the tests work: the app's own folder, the shared storage (/sdcard), or the app's folder on it.
--args: what the programs are given, --env: settings for them. --keep: the app stays installed afterwards.
Needs: ANDROID_HOME, ANDROID_NDK_HOME, JAVA_HOME, and the target of the device (rustup target add armv7-linux-androideabi …).
"""
import argparse, glob, json, os, shutil, subprocess, sys, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
TOP = os.path.dirname(os.path.dirname(HERE))
APP = "app.umodo.tests"
EXE, BAT = (".exe", ".cmd") if os.name == "nt" else ("", "")
SDK, NDK, JDK = (os.environ[k] for k in ("ANDROID_HOME", "ANDROID_NDK_HOME", "JAVA_HOME"))
TOOLS = sorted(glob.glob(SDK + "/build-tools/*"))[-1]
JAR = sorted(glob.glob(SDK + "/platforms/*/android.jar"))[-1]
LLVM = glob.glob(NDK + "/toolchains/llvm/prebuilt/*/bin")[0]
ABIS = {
    "armeabi-v7a": ("armv7-linux-androideabi", "armv7a-linux-androideabi26"),
    "arm64-v8a": ("aarch64-linux-android", "aarch64-linux-android26"),
    "x86_64": ("x86_64-linux-android", "x86_64-linux-android26"),
}


def run(*args, **more):
    p = subprocess.run([str(a) for a in args], capture_output=True, text=True, encoding="utf-8", errors="replace", **more)
    if p.returncode:
        sys.exit(f"{os.path.basename(str(args[0]))} failed:\n{p.stdout[-3000:]}\n{p.stderr[-3000:]}")
    return p.stdout


def programs(asked, abi, to):
    """Builds the test programs and puts them where an APK has its libraries: nothing else in it may be run."""
    target, clang = ABIS[abi]
    env = dict(os.environ)
    env.update({
        f"CC_{target}": f"{LLVM}/{clang}-clang{BAT}", f"AR_{target}": f"{LLVM}/llvm-ar{EXE}",
        f"CARGO_TARGET_{target.upper().replace('-', '_')}_LINKER": f"{LLVM}/{clang}-clang{BAT}",
    })
    names = []
    for crate, what in asked:
        kind, name = ("--example", what[3:]) if what.startswith("ex-") else ("--lib", None) if what == "lib" else ("--test", what)
        how = ["build"] if kind == "--example" else ["test", "--no-run"]
        said = run("cargo", *how, "-p", crate, kind, *([name] if name else []), "--target", target, "--message-format=json", env=env, cwd=TOP)
        built = [m["executable"] for m in map(json.loads, filter(lambda l: l.startswith("{"), said.splitlines())) if m.get("executable")]
        names.append(f"{crate}-{what}".replace("-", "_"))
        run(f"{LLVM}/llvm-strip{EXE}", "-o", f"{to}/lib{names[-1]}.so", built[-1])
    return names


def apk(work, abi):
    """Makes the app out of the manifest, one Java file and the programs."""
    java = f"{JDK}/bin/java{EXE}"
    run(f"{TOOLS}/aapt2{EXE}", "link", "-I", JAR, "--manifest", f"{HERE}/AndroidManifest.xml", "--min-sdk-version", 26, "--target-sdk-version", 36, "-o", f"{work}/app.apk")
    run(f"{JDK}/bin/javac{EXE}", "-nowarn", "--release", 17, "-cp", JAR, "-d", f"{work}/classes", *glob.glob(f"{HERE}/java/**/*.java", recursive=True))
    run(java, "-cp", f"{TOOLS}/lib/d8.jar", "com.android.tools.r8.D8", "--min-api", 26, "--lib", JAR, "--output", work, *glob.glob(f"{work}/classes/**/*.class", recursive=True))
    with zipfile.ZipFile(f"{work}/app.apk", "a", zipfile.ZIP_DEFLATED) as z:
        z.write(f"{work}/classes.dex", "classes.dex")
        for f in glob.glob(f"{work}/lib/{abi}/*.so"):
            z.write(f, f"lib/{abi}/{os.path.basename(f)}")
    run(f"{TOOLS}/zipalign{EXE}", "-f", 4, f"{work}/app.apk", f"{work}/aligned.apk")
    key = f"{work}/../android-tests.keystore"
    if not os.path.exists(key):
        run(f"{JDK}/bin/keytool{EXE}", "-genkeypair", "-keystore", key, "-storepass", "android", "-keypass", "android", "-alias", "debug", "-dname", "CN=Umodo tests", "-keyalg", "RSA", "-keysize", 2048, "-validity", 10000)
    run(java, "-jar", f"{TOOLS}/lib/apksigner.jar", "sign", "--ks", key, "--ks-pass", "pass:android", "--out", f"{work}/tests.apk", f"{work}/aligned.apk")
    return f"{work}/tests.apk"


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("-s", default=os.environ.get("ANDROID_SERIAL"))
    a.add_argument("--at", default="own,shared")
    a.add_argument("--env", default="")
    a.add_argument("--args", default="")
    a.add_argument("--keep", action="store_true")
    a.add_argument("tests", nargs="+")
    a = a.parse_args()
    adb = lambda *x: run(f"{SDK}/platform-tools/adb{EXE}", *(["-s", a.s] if a.s else []), *x)
    abi = adb("shell", "getprop ro.product.cpu.abi").strip()
    target = os.environ.get("CARGO_TARGET_DIR", TOP + "/target")
    work = f"{target}/android-tests/{abi}"
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(f"{work}/lib/{abi}")
    names = programs([t.split(":") for t in a.tests], abi, f"{work}/lib/{abi}")
    adb("install", "-r", apk(work, abi))
    adb("shell", f"appops set {APP} MANAGE_EXTERNAL_STORAGE allow")
    bad = 0
    try:
        for n in names:
            for at in a.at.split(","):
                more = "".join(f" -e {k} '{v}'" for k, v in (("env", a.env), ("args", a.args)) if v)
                said = adb("shell", f"am instrument -w -e run {n} -e at {at}{more} {APP}/.Run").replace("\r", "")
                good = "INSTRUMENTATION_RESULT: ended=0" in said
                bad += not good
                show = [l for l in said.splitlines() if l.startswith("test ")] if good and "_ex_" not in n else said.splitlines()
                print(f"== {n}, {at}, {abi}: {'good' if good else 'FAILED'}", *show[-60:], sep="\n   ", flush=True)
    finally:
        if not a.keep:
            adb("uninstall", APP)
    sys.exit(f"{bad} failed" if bad else 0)


main()
