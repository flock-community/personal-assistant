function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    if (args.title !== undefined) t.name = args.title;
    if (args.notes !== undefined) t.notes = args.notes;
    if (args.deadline !== undefined) {
        if (args.deadline) {
            t.dueDate = new Date(args.deadline + "T00:00:00");
        } else {
            app.delete(t.dueDate);
        }
    }
    if (args.tags !== undefined) {
        t.tagNames = args.tags.join(",");
    }
    if (args.when !== undefined) {
        var when = args.when;
        if (when === "today") {
            app.schedule(t, { for: new Date() });
        } else if (when === "tomorrow") {
            var tomorrow = new Date();
            tomorrow.setDate(tomorrow.getDate() + 1);
            app.schedule(t, { for: tomorrow });
        } else if (when === "evening") {
            app.schedule(t, { for: new Date() });
        } else if (when === "someday") {
            app.move(t, { to: app.lists.byName("Someday") });
        } else if (when === "anytime") {
            app.move(t, { to: app.lists.byName("Anytime") });
        } else {
            app.schedule(t, { for: new Date(when + "T00:00:00") });
        }
    }
    return JSON.stringify(serializeToDo(t));
}
