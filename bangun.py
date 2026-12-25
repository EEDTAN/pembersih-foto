"""Bangun installer Windows: python bangun.py -> rilis\\PembersihFoto-<versi>-Setup.exe

Butuh Rust (cargo), Inno Setup 6, dan onnxruntime.dll dari paket pip `onnxruntime` (folder capi).
  PF_ORT_DIR   folder berisi onnxruntime.dll (bawaan: dari paket onnxruntime di Python ini)
  PF_UJI_FOTO  folder foto; kalau diisi, hasil build dicoba memindai dulu (tidak menghapus apa pun)
Model AI diunduh sekali ke folder model\\ dan dicek SHA-256-nya.
"""
import hashlib, os, re, shutil, subprocess, sys, urllib.request

DIR = os.path.dirname(os.path.abspath(__file__))
os.chdir(DIR)
MODEL = "https://huggingface.co/Xenova/clip-vit-base-patch32/resolve/6b7c523703ae26e39be4b03774966f8571c7f523/onnx/vision_model_q4.onnx"
SHA = "0769eb1d2f6f68927bbfa6e5330df4c4c3c112f89cd43eae28baafa9e6bd34b4"
versi = re.search(r'^version = "(.+)"', open("Cargo.toml", encoding="utf-8").read(), re.M).group(1)

model = os.path.join("model", "clip.onnx")
if not os.path.exists(model):
    os.makedirs("model", exist_ok=True)
    urllib.request.urlretrieve(MODEL, model)
if hashlib.sha256(open(model, "rb").read()).hexdigest() != SHA:
    sys.exit("model\\clip.onnx rusak: hapus filenya lalu jalankan lagi")

ort = os.environ.get("PF_ORT_DIR")
if not ort:
    import onnxruntime
    ort = os.path.join(os.path.dirname(onnxruntime.__file__), "capi")

subprocess.run(["cargo", "build", "--release"], check=True)
isi = os.path.join(DIR, "build", "PembersihFoto")
shutil.rmtree(isi, ignore_errors=True)
os.makedirs(isi)
for f in (os.path.join(os.environ.get("CARGO_TARGET_DIR", "target"), "release", "PembersihFoto.exe"),
          model, "PIHAK-KETIGA.txt", os.path.join(ort, "onnxruntime.dll"), os.path.join(ort, "onnxruntime_providers_shared.dll")):
    shutil.copy2(f, isi)

if os.environ.get("PF_UJI_FOTO"):
    hasil = os.path.join(DIR, "build", "uji.txt")
    subprocess.run([os.path.join(isi, "PembersihFoto.exe"), "--uji", os.environ["PF_UJI_FOTO"], hasil], check=True)
    teks = open(hasil, encoding="utf-8").read()
    print(teks)
    if not teks.startswith("OK"):
        sys.exit("Uji gagal")

iscc = next(p for p in (os.path.expandvars(r"%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"),
                        r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe") if os.path.exists(p))
subprocess.run([iscc, "/Q", f"/DVersi={versi}", f"/DSumber={isi}", f"/DKeluar={os.path.join(DIR, 'rilis')}", "installer.iss"], check=True)
print("Selesai:", os.path.join(DIR, "rilis", f"PembersihFoto-{versi}-Setup.exe"))
