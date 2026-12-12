import json,re,difflib,subprocess,sys
norm=lambda s: re.sub(r"[^a-z0-9]","",s.lower())
script=open("script.txt").read().split()
for m in ["kokoro","zonos3-mini","higgs"]:
    w=json.load(open(f"{m}.words.json"))["words"]
    a=[norm(x) for x in script]; b=[norm(x["word"]) for x in w]
    sm=difflib.SequenceMatcher(a=a,b=b,autojunk=False)
    matched=sum(x.size for x in sm.get_matching_blocks())
    print(f"\n== {m}: {matched}/{len(a)} script words matched exactly")
    for op,i1,i2,j1,j2 in sm.get_opcodes():
        if op!="equal": print(f"  script={' '.join(script[i1:i2])!r} heard={' '.join(x['word'] for x in w[j1:j2])!r}")
    # compare word onsets after pauses with audio energy
    err=subprocess.run(["ffmpeg","-hide_banner","-i",f"{m}.wav","-af","silencedetect=noise=-40dB:d=0.18","-f","null","-"],capture_output=True,text=True).stderr
    ends=[float(x) for x in re.findall(r"silence_end: ([\d.]+)",err)]
    starts=[float(x) for x in re.findall(r"silence_start: ([\d.]+)",err)]
    on=[min((x["start"]-e for x in w),key=abs) for e in ends]
    off=[min((x["end"]-s for x in w),key=abs) for s in starts if s>0.05]
    for n,v in (("onset after pause",on),("offset before pause",off)):
        print(f"  {n}: ASR minus audio (ms) = {[round(d*1000) for d in v]}")
