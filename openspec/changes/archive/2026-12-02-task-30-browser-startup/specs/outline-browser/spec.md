## ADDED Requirements

### Requirement: Responsive browser startup

The browser SHALL draw before waiting for its initial sync and show startup activity in the status bar. After
discovering tracked files, it SHALL prepare their verified format plugins in the background. The status bar SHALL
identify the format being prepared and the count completed out of the total. The browser SHALL accept navigation and
quit during preparation.

#### Scenario: Open a file while its format loads

- **WHEN** the reader opens a file whose format is still loading
- **THEN** the browser opens it when its format is ready if the reader still wants that file
- **AND** the browser can open a file from a ready format while other formats load

#### Scenario: Finish loading

- **WHEN** preparation finishes
- **THEN** startup progress clears and the next open uses the prepared instance
- **AND** a preparation failure is reported without preventing other formats from loading

### Requirement: Exit on terminal disconnect

The browser SHALL exit when its interactive terminal disconnects.

#### Scenario: Close an idle terminal

- **WHEN** the terminal closes while the browser waits for input
- **THEN** the Ardent process exits without another keystroke or termination request
