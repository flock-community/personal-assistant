import { describe, expect, it } from "vitest";
import { linkHref, mailHref, mailSearchHref, pageHref, parseRoute, ROUTED_VIEWS, taskHref, viewHref } from "./route";

describe("the address of a mail or a task", () => {
  it("reads a mail and a task route from the hash", () => {
    expect(parseRoute("#/mail/18c2f")).toEqual({ mail: "18c2f" });
    expect(parseRoute("#/tasks/2b28-43")).toEqual({ task: "2b28-43" });
  });

  it("reads nothing from any other hash, or from a route without an id", () => {
    for (const hash of ["", "#", "#/mail/", "#/tasks/", "#/people/x", "#/mail/a/b", "#/mail/%E0%A4%A"]) {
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

  it("reads a mail search and a Notebook page from the hash, as the backend writes the link of a Thread page", () => {
    expect(parseRoute("#/mail?q=%22Move%20to%20Utrecht%22")).toEqual({ search: '"Move to Utrecht"' });
    expect(parseRoute("#/notebook/Move%20to%20Utrecht")).toEqual({ page: "Move to Utrecht" });
    // A Thread and a Relation can share a title: the kind says which page.
    expect(parseRoute("#/notebook/thread/Anna")).toEqual({ page: "Anna", kind: "thread" });
    expect(parseRoute(pageHref("Anna · Anne", "relation"))).toEqual({ page: "Anna · Anne", kind: "relation" });
  });

  it("refuses a search or a page that is empty, carries more, or does not decode", () => {
    for (const hash of [
      "#/mail?q=",
      "#/mail?q=%20",
      "#/mail?x=a",
      "#/mail?q=a&after=b",
      "#/mail?q=a#/tasks/t1",
      "#/mail?q=%E0%A4%A",
      "#/notebook/",
      "#/notebook/a/b",
      "#/notebook/thread/",
      "#/notebook/thread/a/b",
      "#/notebook/%E0%A4%A",
      "#/notebook?q=a",
    ]) {
      expect(parseRoute(hash), hash).toBeUndefined();
    }
  });

  it("reads a view by its name alone, and writes it back the same way", () => {
    expect(parseRoute("#/tasks")).toEqual({ view: "tasks" });
    expect(parseRoute("#/privacy")).toEqual({ view: "privacy" });
    expect(parseRoute("#/mail")).toEqual({ view: "mail" });
    expect(parseRoute("#/notebook")).toEqual({ view: "notebook" });
    expect(parseRoute("#/erase")).toEqual({ view: "erase" });
    for (const view of ROUTED_VIEWS) expect(parseRoute(viewHref(view)), view).toEqual({ view });
    for (const hash of ["#/tasks/", "#/calendar/", "#/settings/x", "#/erase/", "#/Mail", "#/Tasks", "tasks", "/tasks"]) {
      expect(parseRoute(hash), hash).toBeUndefined();
    }
  });

  it("writes a search and a page so that reading the address gives the same text back", () => {
    for (const text of ['"Tom & Jerry\'s" #1', "from:a@b.nl OR to:a@b.nl", "50% off?/x=y", "#/tasks/t1"]) {
      expect(parseRoute(mailSearchHref(text)), text).toEqual({ search: text });
      expect(parseRoute(pageHref(text.replaceAll("/", " "))), text).toEqual({ page: text.replaceAll("/", " ") });
    }
  });
});
