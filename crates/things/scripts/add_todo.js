function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var props = { name: args.title };
    if (args.notes) props.notes = args.notes;
    if (args.tags && args.tags.length > 0) props.tagNames = args.tags.join(",");
    if (args.deadline) props.dueDate = new Date(args.deadline + "T00:00:00");
    var t = app.ToDo(props);
    if (args.project_id) {
        app.projects.byId(args.project_id).toDos.push(t);
    } else {
        app.toDos.push(t);
    }
    if (args.when) {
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
    if (args.area_id) {
        app.move(t, { to: app.areas.byId(args.area_id) });
    }
    var project = null;
    try { var p = t.project(); if (p && p.id) { project = { id: p.id(), name: p.name() }; } } catch(e) {}
    var area = null;
    try { var a = t.area(); if (a && a.id) { area = { id: a.id(), name: a.name() }; } } catch(e) {}
    var activationDate = null;
    try { var ad = t.activationDate(); if (ad) { activationDate = isoDate(ad); } } catch(e) {}
    var dueDate = null;
    try { var dd = t.dueDate(); if (dd) { dueDate = isoDate(dd); } } catch(e) {}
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
        completion_date: null
    });
}

function isoDate(d) {
    if (!d) return null;
    var year = d.getFullYear();
    var month = String(d.getMonth() + 1).padStart(2, "0");
    var day = String(d.getDate()).padStart(2, "0");
    return year + "-" + month + "-" + day;
}
