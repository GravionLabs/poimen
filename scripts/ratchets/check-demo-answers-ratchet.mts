import { demoAnswers } from "./checks.mjs";
import { ratchet, root } from "./ratchet.mts";

ratchet("demo-answers", demoAnswers(root), "answer it in src/demo/poimen/demo.ts");
