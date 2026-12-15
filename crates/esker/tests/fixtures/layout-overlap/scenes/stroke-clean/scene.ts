// Nothing here is a finding: outlines around their own labels (same svg, another layer and a CSS
// border), a line under an opaque pill, an opted-out stroke and a stroke not yet drawn.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        svg { position: absolute; fill: none; stroke: #f00; stroke-width: 4px }
        text { font: 40px sans-serif; fill: #fff; stroke: none }
        p { position: absolute; margin: 0; font: 40px sans-serif; color: #fff }
      </style>
      <svg width="1280" height="200" style="left:0;top:0">
        <text x="80" y="110">Boxed</text>
        <rect x="60" y="60" width="180" height="80"/>
        <text x="360" y="110">Ring</text>
        <circle cx="400" cy="98" r="70"/>
        <line x1="560" y1="98" x2="900" y2="98"/>
        <rect x="620" y="60" width="200" height="80" fill="#345" stroke="none"/>
        <text x="650" y="110">On pill</text>
        <text x="1000" y="110">Allowed</text>
        <line data-overlap-ok x1="980" y1="98" x2="1180" y2="98"/>
      </svg>
      <p style="left:80px;top:270px">Layered</p>
      <p style="left:370px;top:270px">Round</p>
      <svg width="600" height="200" style="left:0;top:200px">
        <rect x="60" y="50" width="200" height="90"/>
        <circle cx="422" cy="95" r="80"/>
      </svg>
      <div style="position:absolute;left:640px;top:250px;width:220px;height:90px;border:4px solid #f00"></div>
      <p style="left:670px;top:270px">Framed</p>
      <p style="left:960px;top:270px">Pending</p>
      <svg width="300" height="100" style="left:940px;top:250px">
        <path d="M 0 45 L 300 45" pathLength="1" stroke-dasharray="1" stroke-dashoffset="1"/>
      </svg>`;
  },
};
