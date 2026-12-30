package mcrs.capture.mixin;

import com.mojang.blaze3d.vertex.VertexSorting;
import mcrs.capture.TintLog;
import net.minecraft.client.renderer.SectionBufferBuilderPack;
import net.minecraft.client.renderer.chunk.RenderSectionRegion;
import net.minecraft.client.renderer.chunk.SectionCompiler;
import net.minecraft.core.SectionPos;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(SectionCompiler.class)
abstract class SectionCompilerMixin {
	@Inject(method = "compile", at = @At("HEAD"))
	private void mcrs$beginSection(
		SectionPos section,
		RenderSectionRegion region,
		VertexSorting sorting,
		SectionBufferBuilderPack builders,
		CallbackInfoReturnable<SectionCompiler.Results> cir
	) {
		TintLog.begin();
	}

	@Inject(method = "compile", at = @At("RETURN"))
	private void mcrs$endSection(
		SectionPos section,
		RenderSectionRegion region,
		VertexSorting sorting,
		SectionBufferBuilderPack builders,
		CallbackInfoReturnable<SectionCompiler.Results> cir
	) {
		TintLog.end(section, region);
	}
}
