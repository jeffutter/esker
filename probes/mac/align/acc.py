import json,re,subprocess,statistics as st
for m in ["kokoro","zonos3-mini","higgs"]:
    err=subprocess.run(["ffmpeg","-hide_banner","-i",f"{m}.wav","-af","silencedetect=noise=-40dB:d=0.18","-f","null","-"],capture_output=True,text=True).stderr
    # onsets: audio resumes after a pause (exclude trailing silence)
    ends=[float(x) for x in re.findall(r"silence_end: ([\d.]+)",err)]
    dur=float(subprocess.check_output(["ffprobe","-v","error","-show_entries","format=duration","-of","csv=p=0",f"{m}.wav"]))
    ends=[e for e in ends if e<dur-0.1]
    for label,path in (("ASR (parakeet --words)",f"{m}.words.json"),("forced aligner",f"../fa/{m}.fa.json")):
        w=json.load(open(path))["words"]
        # first word whose midpoint lies after the pause = the word that starts there
        d=[round((next(x for x in w if (x["start"]+x["end"])/2>e-0.02)["start"]-e)*1000) for e in ends]
        print(f"{m:12} {label:24} n={len(d)} median|err|={st.median(map(abs,d)):.0f}ms max={max(map(abs,d))}ms  {d}")
