import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import java.io.*;
public class ExportNfc extends GhidraScript {
 public void run() throws Exception {
  DecompInterface decompiler = new DecompInterface();
  decompiler.openProgram(currentProgram);
  PrintWriter out = new PrintWriter(getScriptArgs()[0]);
  FunctionIterator funcs = currentProgram.getFunctionManager().getFunctions(true);
  while(funcs.hasNext() && !monitor.isCancelled()) {
   Function f = funcs.next();
   DecompileResults r = decompiler.decompileFunction(f, 30, monitor);
   out.println("\n/* ADDRESS " + f.getEntryPoint() + " */");
   if(r.decompileCompleted()) out.println(r.getDecompiledFunction().getC());
   else out.println("/* FAILED " + r.getErrorMessage() + " */");
  }
  out.close(); decompiler.dispose();
 }
}
