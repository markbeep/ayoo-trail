// Dev-only switch between the two Q28 prototypes: `?slider=ruler`, else centre-fill. Removed in Task 9.
import { CentreSlider } from "./CentreSlider";
import { RulerSlider } from "./RulerSlider";

export const Slider = new URLSearchParams(location.search).get("slider") === "ruler" ? RulerSlider : CentreSlider;
