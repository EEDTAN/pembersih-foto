"""Bangun installer Windows versi CPU dan GPU.

    python bangun.py          -> keduanya
    python bangun.py CPU      -> hanya CPU (atau GPU)
    hasil: rilis\\PengelompokFoto-<versi>-<CPU|GPU>-Setup.exe

Butuh: Rust (cargo), Inno Setup 6, dan onnxruntime dari pip sebagai sumber DLL:
  CPU: venv dengan paket `onnxruntime`   (PF_PY_CPU, bawaan D:\\pengelompok-wajah-build\\venv-cpu)
  GPU: Python dengan `onnxruntime-gpu` + paket nvidia-* (PF_PY_GPU, bawaan python di PATH)
Isi PF_UJI_FOTO dengan folder foto agar tiap build dicoba memindai dulu (--uji).
"""
import os
import re
import shutil
import subprocess
import sys

DIR = os.path.dirname(os.path.abspath(__file__))
versi = re.search(r'^version = "(.+)"', open(os.path.join(DIR, "Cargo.toml"), encoding="utf-8").read(), re.M).group(1)
PYTHON = {"CPU": os.environ.get("PF_PY_CPU", r"D:\pengelompok-wajah-build\venv-cpu\Scripts\python.exe"),
          "GPU": os.environ.get("PF_PY_GPU", "python")}


def sumber_dll(py, gpu):
    kode = "import onnxruntime,os;print(os.path.join(os.path.dirname(onnxruntime.__file__),'capi'))"
    if gpu:
        kode += ";import nvidia;print(list(nvidia.__path__)[0])"
    return subprocess.run([py, "-c", kode], capture_output=True, text=True, check=True).stdout.splitlines()


subprocess.run(["cargo", "build", "--release"], cwd=DIR, check=True)
target = os.environ.get("CARGO_TARGET_DIR", os.path.join(DIR, "target"))
exe = os.path.join(target, "release", "PengelompokFoto.exe")
iscc = next(p for p in (os.path.expandvars(r"%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"),
                        r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe") if os.path.exists(p))
os.makedirs(os.path.join(DIR, "rilis"), exist_ok=True)

for varian in sys.argv[1:] or ["CPU", "GPU"]:
    gpu = varian == "GPU"
    isi = os.path.join(DIR, "build", varian, "PengelompokFoto")
    shutil.rmtree(isi, ignore_errors=True)
    os.makedirs(isi)
    shutil.copy2(exe, isi)
    capi, *nvidia = sumber_dll(PYTHON[varian], gpu)
    for f in os.listdir(capi):
        if f.endswith(".dll") and (gpu or "cuda" not in f and "tensorrt" not in f):
            shutil.copy2(os.path.join(capi, f), isi)
    if gpu:   # CUDA + cuDNN dibawa utuh; wajah.rs mencari DLL-nya sendiri
        shutil.copytree(nvidia[0], os.path.join(isi, "nvidia"), ignore=shutil.ignore_patterns("__pycache__", "*.py", "*.h", "*.lib"))
    if os.environ.get("PF_UJI_FOTO"):   # folder berisi beberapa foto wajah, untuk mengecek hasil build
        hasil = os.path.join(DIR, "build", varian, "uji.txt")
        subprocess.run([os.path.join(isi, "PengelompokFoto.exe"), "--uji", os.environ["PF_UJI_FOTO"], hasil], check=True)
        teks = open(hasil, encoding="utf-8").read().strip()
        print(varian, teks)
        if not teks.startswith("OK") or gpu != ("GPU" in teks):
            sys.exit(f"Uji {varian} gagal: {teks}")
    subprocess.run([iscc, "/Q", f"/DVersi={versi}", f"/DVarian={varian}", f"/DSumber={isi}",
                    f"/DKeluar={os.path.join(DIR, 'rilis')}", "installer.iss"], cwd=DIR, check=True)
    print("Selesai:", os.path.join(DIR, "rilis", f"PengelompokFoto-{versi}-{varian}-Setup.exe"))
