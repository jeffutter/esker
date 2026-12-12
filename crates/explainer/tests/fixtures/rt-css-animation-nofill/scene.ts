export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `<style>@keyframes go{from{transform:translateX(0)}to{transform:translateX(600px)}}#b{animation:go 0.3s linear}</style><div id="b" style="width:80px;height:80px;background:#c00"></div>`;
  },
};
