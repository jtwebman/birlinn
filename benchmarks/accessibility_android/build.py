"""Assemble a standalone accessibility test APK. Does not install or launch anything."""
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile


def build():
    source = Path(__file__).resolve().parent
    output = source.parents[1] / "target" / "reader-probe.apk"
    output.parent.mkdir(exist_ok=True)
    tools = Path(os.environ["JAVA_HOME"]) / "bin"
    sdk = Path(os.environ["ANDROID_HOME"])
    bt = sdk / "build-tools" / "36.0.0"
    api = sdk / "platforms" / "android-36" / "android.jar"
    suffix = ".bat" if os.name == "nt" else ""
    with tempfile.TemporaryDirectory() as tmp:
        def run(*args):
            subprocess.run(args, cwd=tmp, check=True)

        run(tools / "javac", "-source", "17", "-target", "17", "-classpath", api,
            "-d", "classes", source / "ReaderProbe.java", source / "SearchProbe.java")
        run(bt / ("d8" + suffix), "--lib", api, "--min-api", "32", "--output", ".",
            *sorted((Path(tmp) / "classes").rglob("*.class")))
        run(bt / "aapt2", "link", "--manifest", source / "AndroidManifest.xml",
            "-I", api, "-o", "base.apk")
        with zipfile.ZipFile(Path(tmp) / "base.apk", "a") as apk:
            apk.write(Path(tmp) / "classes.dex", "classes.dex")
        run(bt / "zipalign", "-f", "4", "base.apk", "aligned.apk")
        # The key never leaves this temporary directory. Only sign the test harness.
        run(tools / "keytool", "-genkeypair", "-alias", "probe", "-keyalg", "RSA",
            "-keystore", "local.jks", "-storepass", "android", "-keypass", "android",
            "-dname", "CN=Birlinn Local Test", "-validity", "10")
        run(bt / ("apksigner" + suffix), "sign", "--ks", "local.jks", "--ks-pass",
            "pass:android", "--out", output, "aligned.apk")
        run(bt / ("apksigner" + suffix), "verify", output)
    print(output)


if __name__ == "__main__":
    build()
