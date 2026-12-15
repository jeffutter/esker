// Nothing here is a finding: text that fits, a badge placed to hang off a card and a tight line
// height on a background.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div, h1 { position: absolute; margin: 0; font: 30px sans-serif; color: #fff }
      </style>
      <div style="left:40px;top:40px;width:400px;background:#333;padding:12px">Fits inside</div>
      <div style="left:600px;top:80px;width:300px;height:200px;border:2px solid #f00">
        Card
        <div style="right:-30px;top:-20px;background:#c00;padding:4px 10px">New</div>
      </div>
      <h1 style="left:40px;top:400px;font-size:64px;line-height:0.9;background:#345">Tight gypsy</h1>
      <svg width="400" height="100" style="position:absolute;left:600px;top:400px">
        <rect x="0" y="0" width="200" height="60" fill="#345"/>
        <text x="20" y="40" font-size="30" fill="#fff">On box</text>
      </svg>`;
  },
};
