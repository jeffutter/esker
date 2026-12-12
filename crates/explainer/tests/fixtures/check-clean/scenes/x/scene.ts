// Everything the deny-list probe allowed.
export default {
  mount(root: ShadowRoot) {
    const host = document.createElement("div");
    const open = host.attachShadow({ mode: "open" });
    open.innerHTML = `<style>.a { animation: spin 1s linear infinite; transition: opacity 1s; }</style>
      <svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>`;
    root.append(host);
    host.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 1000, fill: "both" });
    const src = "onmessage = (e) => postMessage(e.data * 2);";
    this.worker = new Worker(URL.createObjectURL(new Blob([src])));
  },
  async seek(t: number) {
    const ctx = (document.querySelector("canvas") as HTMLCanvasElement).getContext("2d")!;
    ctx.fillRect(0, 0, t, 10);
    this.worker.postMessage(t);
    await new Promise((resolve) => (this.worker.onmessage = resolve));
  },
};
