import { describe, expect, it } from "vitest";
import { formatPlanningMemories, parsePlanContent, validatePlanDependencies } from "./planner.js";

describe("intelligent planning safeguards", () => {
  it("parses plain JSON and fenced JSON model responses", () => {
    const plan = { summary: "Read inbox", steps: [{ dependsOn: [] }], limitations: [] };
    expect(parsePlanContent(JSON.stringify(plan))).toEqual(plan);
    expect(parsePlanContent(`\`\`\`json\n${JSON.stringify(plan)}\n\`\`\``)).toEqual(plan);
  });

  it("rejects out-of-range and self-referential dependencies", () => {
    expect(() => validatePlanDependencies([{ dependsOn: [2] }, { dependsOn: [] }])).toThrow(/invalid step dependency/);
    expect(() => validatePlanDependencies([{ dependsOn: [0] }])).toThrow(/invalid step dependency/);
  });

  it("rejects dependency cycles while allowing a valid DAG", () => {
    expect(() => validatePlanDependencies([{ dependsOn: [1] }, { dependsOn: [0] }])).toThrow(/dependency cycle/);
    expect(() => validatePlanDependencies([{ dependsOn: [] }, { dependsOn: [0] }, { dependsOn: [0, 1] }])).not.toThrow();
  });

  it("bounds memory context and treats it as structured data", () => {
    const content = "  preference ".repeat(120);
    const context = JSON.parse(formatPlanningMemories([
      { category: "project", importance: 5, content },
      { category: "routine", importance: 2, content: "Morning review" }
    ])) as Array<{ content: string }>;
    expect(context).toHaveLength(2);
    expect(context[0]!.content.length).toBeLessThanOrEqual(900);
    expect(context[1]!.content).toBe("Morning review");
  });
});