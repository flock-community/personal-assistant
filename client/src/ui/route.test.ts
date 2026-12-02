import { describe, expect, it } from "vitest";
import { linkHref, mailHref, parseRoute, taskHref } from "./route";

describe("the address of a mail or a task", () => {
  it("reads a mail and a task route from the hash", () => {
    expect(parseRoute("#/mail/18c2f")).toEqual({ mail: "18c2f" });
    expect(parseRoute("#/tasks/2b28-43")).toEqual({ task: "2b28-43" });
  });

  it("reads nothing from any other hash, or from a route without an id", () => {
    for (const hash of ["", "#", "#/mail", "#/mail/", "#/tasks/", "#/notebook/x", "#/mail/a/b", "#/mail/%E0%A4%A"]) {
      expect(parseRoute(hash)).toBeUndefined();
    }
  });

  it("writes an id so that reading the address gives the same id back", () => {
    expect(mailHref("18c2f")).toBe("#/mail/18c2f");
    expect(taskHref("2b28-43")).toBe("#/tasks/2b28-43");
    expect(parseRoute(mailHref("a/b c"))).toEqual({ mail: "a/b c" });
  });

  it("keeps an id that holds the text of another address as the id of its own kind", () => {
    for (const id of ["#/tasks/t1", "m1/../tasks/t1", "m1#/tasks/t1", "m1?x=#/tasks/t1", "%2Ftasks%2Ft1", "..", "tasks"]) {
      expect(parseRoute(mailHref(id)), id).toEqual({ mail: id });
      expect(parseRoute(taskHref(id)), id).toEqual({ task: id });
      expect(parseRoute(linkHref({ kind: "MAIL", id, title: "#/tasks/t1" })), id).toEqual({ mail: id });
    }
  });

  it("gives a link the address of its kind", () => {
    expect(linkHref({ kind: "MAIL", id: "m1", title: "Invoice" })).toBe("#/mail/m1");
    expect(linkHref({ kind: "TASK", id: "t1", title: "Report" })).toBe("#/tasks/t1");
  });
});
