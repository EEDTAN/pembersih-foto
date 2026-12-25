"""Hitung vektor teks CLIP untuk tiap kalimat di kata.json -> src/kata.bin (dipakai app lewat include_bytes).

    python alat/buat_kata.py <folder model Xenova/clip-vit-base-patch32>

Isi kata.bin: untuk tiap kalimat, 1 byte nomor kategori lalu 512 angka f32.
"""
import json, os, struct, sys
import numpy as np, onnxruntime as ort
from tokenizers import Tokenizer

DIR = os.path.dirname(os.path.abspath(__file__))
kata = json.load(open(os.path.join(DIR, "kata.json"), encoding="utf-8"))
assert list(kata) == ["layar", "dokumen", "struk", "meme", "slide", "foto"], "urutan harus sama dengan ai.rs"
tok = Tokenizer.from_file(os.path.join(sys.argv[1], "tokenizer.json"))
tok.no_padding(); tok.no_truncation()
sesi = ort.InferenceSession(os.path.join(sys.argv[1], "onnx", "text_model.onnx"), providers=["CPUExecutionProvider"])
masukan = {i.name for i in sesi.get_inputs()}
with open(os.path.join(DIR, "..", "src", "kata.bin"), "wb") as f:
    for k, kalimat in enumerate(kata.values()):
        for p in kalimat:
            ids = np.array([tok.encode(p.lower()).ids], np.int64)
            inp = {"input_ids": ids, "attention_mask": np.ones_like(ids)}
            v = sesi.run(["text_embeds"], {n: a for n, a in inp.items() if n in masukan})[0][0]
            f.write(struct.pack("B", k) + (v / np.linalg.norm(v)).astype("<f4").tobytes())
