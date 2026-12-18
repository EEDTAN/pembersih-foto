"""Tes cepat aturan folder, salin/pindah, dan kembalikan. Jalankan: python tes.py"""
import os
import tempfile

import numpy as np

import app

with tempfile.TemporaryDirectory() as d:
    app.RIWAYAT = os.path.join(d, "riwayat.json")   # jangan sentuh riwayat asli

    # aturan folder
    assert app.folder_untuk(set(), False, "Bersama") == []
    assert app.folder_untuk({"Sari", "Budi"}, False, "Bersama") == ["Budi", "Sari"]
    assert app.folder_untuk({"Sari", "Budi"}, True, "Bersama") == ["Bersama"]
    assert app.folder_untuk({"Budi"}, True, "Bersama") == ["Budi"]

    # kenali: wajah mirip dapat nama, wajah lain tidak
    v = np.zeros(512, np.float32); v[0] = 1
    w = np.zeros(512, np.float32); w[1] = 1
    assert app.kenali(v * 3, {"Budi": v[None]}) == "Budi"
    assert app.kenali(w, {"Budi": v[None]}) == ""

    # pindah ke dua folder, lalu kembalikan
    foto = os.path.join(d, "a.jpg")
    open(foto, "wb").write(b"isi")
    tujuan = [os.path.join(d, "Budi"), os.path.join(d, "Sari")]
    assert app.jalankan([(foto, tujuan)], "pindah") == (1, 0)
    assert not os.path.exists(foto)
    assert all(open(os.path.join(t, "a.jpg"), "rb").read() == b"isi" for t in tujuan)
    assert app.jalankan([(foto, tujuan)], "salin") == (0, 1)       # sudah ada -> dilewati
    assert app.kembalikan_terakhir() == (2, 0)
    assert os.path.exists(foto) and not any(os.path.exists(os.path.join(t, "a.jpg")) for t in tujuan)

    # riwayat versi lama ([sumber, tujuan] tanpa jenis) tetap bisa dikembalikan
    os.makedirs(tujuan[0], exist_ok=True)
    os.replace(foto, os.path.join(tujuan[0], "a.jpg"))
    app.simpan_riwayat([{"waktu": "x", "mode": "pindah", "item": [[foto, os.path.join(tujuan[0], "a.jpg")]]}])
    assert app.folder_hasil_lama() == {"Budi"}
    assert app.kembalikan_terakhir() == (1, 0) and os.path.exists(foto)

print("Semua tes lulus.")
