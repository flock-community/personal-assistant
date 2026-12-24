function run() {
    var app = Application("Things3");
    var projects = readProjects(app.projects);

    var seen = {};
    projects.forEach(function(p) { seen[p.id] = true; });

    var todos = [];
    function collect(toDos) {
        if (toDos.id().every(function(id) { return seen[id]; })) return;
        readToDos(toDos).forEach(function(t) {
            if (seen[t.id]) return;
            seen[t.id] = true;
            if (t.status === "open") todos.push(t);
        });
    }

    // Anytime holds most of what the others hold, so after it many of them add nothing and are not read in full.
    ["Anytime", "Someday", "Upcoming", "Inbox", "Today"].forEach(function(name) {
        collect(app.lists.byName(name).toDos);
    });
    projects.forEach(function(p) { collect(app.projects.byId(p.id).toDos); });
    app.areas.id().forEach(function(id) { collect(app.areas.byId(id).toDos); });

    return JSON.stringify({ projects: projects, todos: todos });
}
