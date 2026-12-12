// check fixture
export default {
  mount(root) { const b = new Blob(["setInterval(() => postMessage(1), 10);"]); },
};
