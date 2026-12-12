import json
L=lambda n: json.load(open(f"h-{n}.json"))
for a,b in [("shell-none-fast-1-a","shell-none-fast-1-b"),("shell-metal-fast-1-a","shell-metal-fast-1-b"),("shell-none-fast-1-a","shell-none-fast-4-c"),("shell-metal-fast-1-a","shell-metal-fast-4-c"),("shell-metal-fast-1-a","shell-metal-fast-8-d")]:
    d=[i for i,(x,y) in enumerate(zip(L(a),L(b))) if x!=y]
    print(a,"vs",b,":",len(d),"of 600 differ",d[:12])
