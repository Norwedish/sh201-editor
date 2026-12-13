import { render } from "solid-js/web";
import { Panel } from "./Panel";
import "../prototype.css";

const root = document.getElementById("app");
if (root) render(() => <Panel />, root);
