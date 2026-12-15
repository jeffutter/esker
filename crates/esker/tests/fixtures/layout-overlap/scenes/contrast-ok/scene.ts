// Contrast that passes or cannot be judged: 4.54:1 on white, large text at 3.1:1, text over a
// gradient and over a background picture, and failing text marked data-overlap-ok.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div { position: absolute; margin: 0; font-family: sans-serif }
      </style>
      <div style="left:40px;top:40px;font-size:24px;color:#767676;background:#fff">Just enough</div>
      <div style="left:40px;top:100px;font-size:40px;color:#8c8c8c;background:#fff">Large enough</div>
      <div style="left:40px;top:180px;font-size:40px;color:#888;background:linear-gradient(#888,#999)">Over a gradient</div>
      <div style="left:40px;top:260px;font-size:40px;color:#888;background:#888 url(data:image/gif;base64,R0lGODlhAQABAIAAAIiIiAAAACH5BAAAAAAALAAAAAABAAEAAAICRAEAOw==)">Over a picture</div>
      <div data-overlap-ok style="left:600px;top:40px;font-size:40px;color:#999;background:#aaa">Low on purpose</div>`;
  },
};
