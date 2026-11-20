import { createContext, useContext } from "react";

/** What the assistant is called (ADR 0055): the backend's name once it has answered. */
export const AssistantName = createContext("Milo");

export const useAssistantName = () => useContext(AssistantName);
