function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var todos;
    if (args.list === "Inbox") {
        todos = app.lists.byName("Inbox").toDos();
    } else if (args.list === "Today") {
        todos = app.lists.byName("Today").toDos();
    } else if (args.list === "Upcoming") {
        todos = app.lists.byName("Upcoming").toDos();
    } else if (args.list === "Anytime") {
        todos = app.lists.byName("Anytime").toDos();
    } else if (args.list === "Someday") {
        todos = app.lists.byName("Someday").toDos();
    } else if (args.list === "Logbook") {
        todos = app.lists.byName("Logbook").toDos();
    } else if (args.list === "Trash") {
        todos = app.lists.byName("Trash").toDos();
    } else {
        todos = app.lists.byName("Today").toDos();
    }
    return JSON.stringify(todos.map(function(t) { return serializeToDo(t); }));
}
