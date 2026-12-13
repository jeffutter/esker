// Known layout problems: text over a picture (#cap on #pic), a box past the right edge (#edge),
// text cut off by overflow: hidden (#clip), a 6 px speck over text (#dot, under the default
// minimum area) and an overlap that is marked intentional (#ok-cap on #ok-pic).
const GIF = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div, p, img { position: absolute; margin: 0; font: 40px sans-serif; color: #fff }
      </style>
      <img id="pic" src="${GIF}" style="left:100px;top:100px;width:400px;height:200px">
      <p id="cap" style="left:150px;top:150px">Caption</p>
      <div id="edge" style="left:1200px;top:500px;width:200px;height:100px;background:#c00"></div>
      <div id="clip" style="left:100px;top:400px;width:100px;height:50px;overflow:hidden;white-space:nowrap">A long clipped label</div>
      <p id="dotlabel" style="left:600px;top:300px">Dot</p>
      <img id="dot" src="${GIF}" style="left:610px;top:310px;width:6px;height:6px">
      <img id="ok-pic" src="${GIF}" style="left:700px;top:100px;width:400px;height:200px">
      <p id="ok-cap" data-overlap-ok style="left:750px;top:150px">Intended</p>`;
  },
};
