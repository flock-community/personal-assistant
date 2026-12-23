function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var props = { name: args.title };
    if (args.notes) props.notes = args.notes;
    if (args.tags && args.tags.length > 0) props.tagNames = args.tags.join(",");
    if (args.deadline) props.dueDate = new Date(args.deadline + "T00:00:00");
    var p = app.Project(props);
    app.projects.push(p);
    if (args.when) {
        var when = args.when;
        if (when === "today") {
            app.schedule(p, { for: new Date() });
        } else if (when === "tomorrow") {
            var tomorrow = new Date();
            tomorrow.setDate(tomorrow.getDate() + 1);
            app.schedule(p, { for: tomorrow });
        } else if (when === "someday") {
            app.move(p, { to: app.lists.byName("Someday") });
        } else if (when === "anytime") {
            app.move(p, { to: app.lists.byName("Anytime") });
        } else {
            app.schedule(p, { for: new Date(when + "T00:00:00") });
        }
    }
    if (args.area_id) {
        app.move(p, { to: app.areas.byId(args.area_id) });
    }
    var area = null;
    try { var a = p.area(); if (a && a.id) { area = { id: a.id(), name: a.name() }; } } catch(e) {}
    var activationDate = null;
    try { var ad = p.activationDate(); if (ad) { activationDate = isoDate(ad); } } catch(e) {}
    var dueDate = null;
    try { var dd = p.dueDate(); if (dd) { dueDate = isoDate(dd); } } catch(e) {}
    var tags = [];
    try { var tn = p.tagNames(); if (tn) { tags = tn.split(",").map(function(s) { return s.trim(); }).filter(function(s) { return s.length > 0; }); } } catch(e) {}
    return JSON.stringify({
        id: p.id(),
        title: p.name(),
        notes: p.notes(),
        status: p.status(),
        activation_date: activationDate,
        due_date: dueDate,
        tags: tags,
        area: area,
        creation_date: isoDate(p.creationDate()),
        modification_date: isoDate(p.modificationDate()),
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
