// Nothing overlaps, nothing leaves the canvas, nothing is clipped.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        h1, p { position: absolute; margin: 0; left: 100px; color: #fff; font-family: sans-serif }
        h1 { top: 100px; font-size: 60px }
        p { top: 300px; font-size: 30px }
      </style>
      <h1>Heading</h1>
      <p>Body text below it.</p>`;
  },
};
