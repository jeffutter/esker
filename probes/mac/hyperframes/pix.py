import sys,subprocess
def raw(d): return subprocess.run(["ffmpeg","-loglevel","error","-framerate","60","-i",f"{d}/frame_%06d.png","-f","rawvideo","-pix_fmt","rgb24","-"],stdout=subprocess.PIPE)
def stream(d): return subprocess.Popen(["ffmpeg","-loglevel","error","-framerate","60","-i",f"{d}/frame_%06d.png","-f","rawvideo","-pix_fmt","rgb24","-"],stdout=subprocess.PIPE).stdout
for a,b in zip(sys.argv[1::2],sys.argv[2::2]):
    A,B=stream(a),stream(b); n=1920*1080*3; frames=0; worst=0; counts=[]
    while True:
        x=A.read(n); y=B.read(n)
        if len(x)<n: break
        if x!=y:
            frames+=1; px=0
            for r in range(1080):
                s=r*5760; p=x[s:s+5760]; q=y[s:s+5760]
                if p!=q:
                    bad={i//3 for i in range(5760) if p[i]!=q[i]}; px+=len(bad); worst=max(worst,max(abs(p[i]-q[i]) for i in range(5760)))
            counts.append(px)
    counts.sort()
    print(f"{a} vs {b}: frames differing={frames} pixels/frame median={counts[len(counts)//2] if counts else 0} max={counts[-1] if counts else 0} worst channel delta={worst}")
