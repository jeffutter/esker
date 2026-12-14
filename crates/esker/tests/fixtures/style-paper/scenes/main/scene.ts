export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <div style="position:absolute;inset:0;background:var(--color-bg);color:var(--color-fg)">
        <h1 id="h" style="margin:40px;font:700 var(--size-heading) var(--font-display)">Hello paper</h1>
        <p id="p" style="margin:40px;font:400 var(--size-body) var(--font-body)">Body text in Nunito</p>
      </div>`;
  },
};
