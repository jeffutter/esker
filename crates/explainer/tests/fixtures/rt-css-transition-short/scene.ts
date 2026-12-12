export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `<style>#b{transition:transform 0.3s linear}</style><div id="b" style="width:80px;height:80px;background:#c00"></div>`;
    const b = root.getElementById("b") as HTMLElement;
    b.offsetWidth;
    b.style.transform = "translateX(600px)";
  },
};
