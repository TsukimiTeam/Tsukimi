import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import type { Task } from "@tsukimi/types";

/** Task state is supplied by the owner; observing a task never owns its execution. */
export const useTasksStore = defineStore("tasks", () => {
  const tasks = shallowRef<Task[]>([]);
  const activeTasks = computed(() => tasks.value.filter(task =>
    ["pending", "running", "paused", "cancel_requested"].includes(task.state)));
  const sortedTasks = computed(() => [...tasks.value].sort((a, b) => b.updatedAt - a.updatedAt || b.index - a.index));
  function upsertTask(task: Task): void {
    const index = tasks.value.findIndex(item => item.id === task.id);
    if (index < 0) { tasks.value = [task, ...tasks.value]; return; }
    const previous = tasks.value[index];
    if (previous && previous.updatedAt > task.updatedAt) return;
    const next = [...tasks.value];
    next[index] = task;
    tasks.value = next;
  }
  return { tasks, activeTasks, sortedTasks, upsertTask };
});
