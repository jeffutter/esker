// Every stroke here crosses a label and is a stroke-text finding: an outline painted after and
// before its label, a line, a path of several subpaths, a stroke in another layer and a CSS
// border.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        svg { position: absolute; fill: none; stroke: #f00; stroke-width: 4px }
        text { font: 60px sans-serif; fill: #fff; stroke: none }
        p { position: absolute; margin: 0; font: 60px sans-serif; color: #fff }
      </style>
      <svg id="main" width="1280" height="200" style="left:0;top:0">
        <text id="after-label" x="100" y="120">62%</text>
        <rect id="after" x="60" y="60" width="100" height="80"/>
        <rect id="before" x="360" y="60" width="100" height="80"/>
        <text id="before-label" x="400" y="120">62%</text>
        <line id="rule" x1="600" y1="100" x2="900" y2="100"/>
        <text id="ruled" x="650" y="120">Ruled</text>
        <text id="snowed" x="1040" y="120">Snow</text>
        <path id="flake" d="M 1000 100 h 200 M 1100 40 v 120 M 1060 60 l 80 80"/>
      </svg>
      <p id="html" style="left:120px;top:270px">Under</p>
      <svg id="layer" width="400" height="100" style="left:100px;top:250px">
        <line id="cross" x1="0" y1="50" x2="300" y2="50"/>
      </svg>
      <p id="framed" style="left:750px;top:270px">Framed</p>
      <div id="frame" style="position:absolute;left:600px;top:250px;width:196px;height:96px;border:4px solid #f00"></div>`;
  },
};
