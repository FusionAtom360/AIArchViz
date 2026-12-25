// SPDX-License-Identifier: MIT
// The exposure and average luminance the renderer last read back for the view
// (T-605), by which the loading screen knows that the light is steady.

#pragma once

#include "CoreMinimal.h"
#include "SceneViewExtension.h"

namespace ArchViz
{
	class FLightWatch final : public FSceneViewExtensionBase
	{
	public:
		FLightWatch(const FAutoRegister& Register, UWorld* InWorld) : FSceneViewExtensionBase(Register), World(InWorld) {}

		virtual void SetupViewFamily(FSceneViewFamily&) override {}
		virtual void SetupView(FSceneViewFamily& Family, FSceneView& View) override;
		virtual void BeginRenderViewFamily(FSceneViewFamily&) override {}

		/** Zero until a view of the world has been drawn and read back. */
		double Luminance() const { return Lum; }
		double Exposure() const { return Exp; }

	private:
		TWeakObjectPtr<UWorld> World;
		double Lum = 0;
		double Exp = 0;
	};
}
