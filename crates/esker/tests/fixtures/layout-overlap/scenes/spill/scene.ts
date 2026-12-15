// Code and text that leave their visual box: an HTML block too narrow, one too short, a scrolling
// panel (cut off, since a frame cannot scroll) and svg text longer than the rect behind it, even when most of it lies outside the rect.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div, pre { position: absolute; margin: 0; font: 24px/1.4 monospace; color: #fff }
      </style>
      <pre id="code" style="left:40px;top:40px;width:200px;background:#333">const answer = computeTheAnswer(question);</pre>
      <div id="short" style="left:700px;top:40px;width:200px;height:40px;border:2px solid #f00">one<br>two<br>three<br>four</div>
      <div id="scroll" style="left:40px;top:300px;width:200px;height:40px;overflow:auto;background:#333">one<br>two<br>three<br>four</div>
      <svg width="800" height="100" style="position:absolute;left:400px;top:300px">
        <rect id="bar" x="0" y="0" width="300" height="80" fill="#345"/>
        <text id="long" x="20" y="50" font-size="30" fill="#fff">A label far longer than its box</text>
      </svg>
      <svg width="800" height="100" style="position:absolute;left:40px;top:460px">
        <rect id="farbox" x="0" y="0" width="150" height="80" fill="#345"/>
        <text id="far" x="20" y="50" font-size="24" font-family="monospace" fill="#fff">const answer = computeTheAnswer(question);</text>
      </svg>
      <svg width="800" height="100" style="position:absolute;left:40px;top:580px">
        <rect id="endbox" x="650" y="0" width="150" height="80" fill="#345"/>
        <text id="endtext" x="780" y="50" text-anchor="end" font-size="24" font-family="monospace" fill="#fff">const answer = computeTheAnswer(question);</text>
      </svg>`;
  },
};
