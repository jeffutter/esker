// check fixture
import type { SceneModule } from "../../scene";
import { ui } from "../lib/ui.ts";
export { ui as again } from "../lib/ui.ts";
export default {
  mount() { return ui; },
};
