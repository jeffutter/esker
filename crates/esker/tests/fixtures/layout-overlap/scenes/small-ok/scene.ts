// Small text marked data-overlap-ok, text at the floor and small svg text a viewBox scales up.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div { position: absolute; margin: 0; font-family: sans-serif; color: #fff }
      </style>
      <div data-overlap-ok style="left:40px;top:40px;font-size:18px">Small on purpose</div>
      <div style="left:40px;top:200px;font-size:24px">Exactly 24</div>
      <svg viewBox="0 0 200 50" width="400" height="100" style="position:absolute;left:40px;top:300px">
        <text x="10" y="30" font-size="14" fill="#fff">Scaled up to 28</text>
      </svg>`;
  },
};
