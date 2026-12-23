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
            app.delete(t.dueDate());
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
    var project = null;
    try { var p = t.project(); if (p && p.id) { project = { id: p.id(), name: p.name() }; } } catch(e) {}
    var area = null;
    try { var a = t.area(); if (a && a.id) { area = { id: a.id(), name: a.name() }; } } catch(e) {}
    var activationDate = null;
    try { var ad = t.activationDate(); if (ad) { activationDate = isoDate(ad); } } catch(e) {}
    var dueDate = null;
    try { var dd = t.dueDate(); if (dd) { dueDate = isoDate(dd); } } catch(e) {}
    var completionDate = null;
    try { var cd = t.completionDate(); if (cd) { completionDate = isoDate(cd); } } catch(e) {}
    var tags = [];
    try { var tn = t.tagNames(); if (tn) { tags = tn.split(",").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; }); } } catch(e) {}
    return JSON.stringify({
        id: t.id(),
        title: t.name(),
        notes: t.notes(),
        status: t.status(),
        activation_date: activationDate,
        due_date: dueDate,
        tags: tags,
        project: project,
        area: area,
        creation_date: isoDate(t.creationDate()),
        modification_date: isoDate(t.modificationDate()),
        completion_date: completionDate
    });
}

function isoDate(d) {
    if (!d) return null;
    var year = d.getFullYear();
    var month = String(d.getMonth() + 1).padStart(2, "0");
    var day = String(d.getDate()).padStart(2, "0");
    return year + "-" + month + "-" + day;
}
