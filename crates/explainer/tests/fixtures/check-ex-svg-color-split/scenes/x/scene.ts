// check fixture
export default {
  split(root, a) { root.innerHTML = `<svg>${a}<rect fill="#f2c14e"/></svg>`; },
  nested(root) { root.innerHTML = `<svg>${[1].map(n => `<rect fill="#f2c14e"/>`).join('')}</svg>`; },
  clean(root, a) { root.innerHTML = `<svg>${a}<rect fill="var(--fill-blue)"/></svg>`; },
};
