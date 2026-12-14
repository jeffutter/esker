// A cover smaller than the text leaves part of it showing: still an overlap finding.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div, p { position: absolute; margin: 0; font: 60px sans-serif; color: #fff }
      </style>
      <p id="under" style="left:600px;top:200px">Half hidden</p>
      <p id="small" style="left:600px;top:200px;width:100px;height:80px;background:#c00">X</p>`;
  },
};
