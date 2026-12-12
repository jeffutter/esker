# Forced alignment with Qwen3-ForcedAligner (the model audio.cpp also ships), run locally on CPU.
import json, sys, time, torch
from qwen_asr import Qwen3ForcedAligner
m = Qwen3ForcedAligner.from_pretrained("Qwen/Qwen3-ForcedAligner-0.6B", dtype=torch.float32, device_map="cpu")
text = open("../align/script.txt").read()
for n in ["kokoro", "zonos3-mini", "higgs"]:
    t = time.time()
    r = m.align(audio=f"../align/{n}.wav", text=text, language="English")[0]
    words = [{"word": i.text, "start": i.start_time, "end": i.end_time} for i in r]
    json.dump({"words": words}, open(f"{n}.fa.json", "w"), indent=1)
    print(n, len(words), "words", f"{time.time()-t:.1f}s")
