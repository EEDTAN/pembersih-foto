"""Bangun installer Windows.

    python bangun.py          -> versi CPU atau GPU, tergantung onnxruntime yang terpasang di Python ini
    hasil: rilis\\PengelompokFoto-<versi>-<CPU|GPU>-Setup.exe

Versi CPU dibangun dari Python yang memakai paket `onnxruntime`,
versi GPU dari Python yang memakai `onnxruntime-gpu` + paket nvidia-* (lihat README).
"""
import importlib.metadata as md
import os
import re
import shutil
import subprocess
import sys

DIR = os.path.dirname(os.path.abspath(__file__))
versi = re.search(r'^VERSI = "(.+)"', open(os.path.join(DIR, "app.py"), encoding="utf-8").read(), re.M).group(1)
try:
    md.version("onnxruntime-gpu")
    varian = "GPU"
except md.PackageNotFoundError:
    varian = "CPU"
kerja = os.path.join(DIR, "build", varian)
dist = os.path.join(kerja, "dist")
print(f"Membangun versi {versi} {varian} dengan {sys.executable}")

ikon = os.path.join(DIR, "ikon.ico")   # path absolut: PyInstaller membaca path relatif dari folder spec
perintah = [sys.executable, "-m", "PyInstaller", os.path.join(DIR, "app.py"), "--name", "PengelompokFoto",
            "--windowed", "--noconfirm", "--clean", "--icon", ikon, "--add-data", ikon + ";.",
            "--collect-data", "customtkinter", "--distpath", dist, "--workpath", os.path.join(kerja, "work"),
            "--specpath", kerja]
if varian == "GPU":
    import nvidia   # paket nvidia-* (CUDA + cuDNN) dibawa utuh; app.py mencari DLL-nya sendiri
    perintah += ["--add-data", list(nvidia.__path__)[0] + ";nvidia"]
subprocess.run(perintah, cwd=DIR, check=True)

iscc = next(p for p in (os.path.expandvars(r"%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"),
                        r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe") if os.path.exists(p))
os.makedirs(os.path.join(DIR, "rilis"), exist_ok=True)
subprocess.run([iscc, "/Q", f"/DVersi={versi}", f"/DVarian={varian}",
                f"/DSumber={os.path.join(dist, 'PengelompokFoto')}", f"/DKeluar={os.path.join(DIR, 'rilis')}",
                "installer.iss"], cwd=DIR, check=True)
print("Selesai:", os.path.join(DIR, "rilis", f"PengelompokFoto-{versi}-{varian}-Setup.exe"))
shutil.rmtree(os.path.join(kerja, "work"), ignore_errors=True)
