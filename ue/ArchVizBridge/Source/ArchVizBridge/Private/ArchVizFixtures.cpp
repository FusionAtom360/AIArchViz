// SPDX-License-Identifier: MIT
// Light fixtures (T-561; spec 12.3, 12.4): a light's beam and size from
// scene.json, and the lens or tubes that glow with it.

#include "ArchVizLoadCommon.h"

#include "ArchVizModel.h"
#include "ArchVizRuntime.h"
#include "Components/RectLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Dom/JsonObject.h"
#include "Materials/MaterialInstanceDynamic.h"

namespace ArchViz
{
	namespace
	{
		constexpr double NmPerCm = 1e7;

		/** The beam of a spot light scene.json gives no angle (DEC-65). */
		constexpr double DefaultConeDegrees = 90;

		/** The widest half angle a spot is given. */
		constexpr double MaxHalfConeDegrees = 80;

		bool IsSha256(const FString& Text)
		{
			int32 Digits = 0;
			for (const TCHAR C : Text)
			{
				Digits += FChar::IsHexDigit(C) ? 1 : 0;
			}
			return Text.Len() == 64 && Digits == 64;
		}

		/**
		 * The area in square meters of a section's faces that do not point
		 * straight up: those turned up lie against the housing or the ceiling
		 * and give off nothing.
		 */
		double LitArea(const FModelSection& Section)
		{
			double SquareCm = 0;
			for (int32 I = 0; I + 2 < Section.Indices.Num(); I += 3)
			{
				const FVector& A = Section.Positions[Section.Indices[I]];
				const FVector& B = Section.Positions[Section.Indices[I + 1]];
				const FVector& C = Section.Positions[Section.Indices[I + 2]];
				if (Section.Normals[Section.Indices[I]].Z < 0.99)
				{
					SquareCm += FVector::CrossProduct(B - A, C - A).Size() / 2;
				}
			}
			return SquareCm / 1e4;
		}
	}

	bool ParseLight(const FJsonObject& Object, FLight& Out)
	{
		FString Kind;
		const TArray<TSharedPtr<FJsonValue>>* At = nullptr;
		double X = 0, Y = 0, Z = 0;
		if (!Object.TryGetStringField(TEXT("id"), Out.Id) || !Object.TryGetStringField(TEXT("kind"), Kind) ||
			!Object.TryGetNumberField(TEXT("lumens"), Out.Lumens) ||
			!Object.TryGetNumberField(TEXT("kelvin"), Out.Kelvin) ||
			!Object.TryGetArrayField(TEXT("position"), At) || At->Num() != 3 || !(*At)[0]->TryGetNumber(X) ||
			!(*At)[1]->TryGetNumber(Y) || !(*At)[2]->TryGetNumber(Z))
		{
			return false;
		}
		if (Kind == TEXT("point"))
		{
			Out.Kind = ELight::Point;
		}
		else if (Kind == TEXT("spot"))
		{
			Out.Kind = ELight::Spot;
		}
		else if (Kind == TEXT("rect"))
		{
			Out.Kind = ELight::Rect;
		}
		else
		{
			return false;
		}
		Out.Position = WorldNmToUe(X, Y, Z);
		// null without a profile.
		const TSharedPtr<FJsonObject>* Ies = nullptr;
		Out.bIes = Object.TryGetObjectField(TEXT("ies"), Ies);
		// The file is named by its hash. Anything else names no file.
		FString Hash;
		if (Out.bIes && (*Ies)->TryGetStringField(TEXT("content_hash"), Hash) && Hash.RemoveFromStart(TEXT("sha256:")) &&
			IsSha256(Hash))
		{
			Out.Ies = FString::Printf(TEXT("assets/%s.ies"), *Hash);
		}
		double Turns = 0;
		if (Object.TryGetNumberField(TEXT("quarter_turns"), Turns))
		{
			if (!(Turns >= 0 && Turns <= 3 && Turns == FMath::FloorToDouble(Turns)))
			{
				return false;
			}
			Out.Turns = static_cast<int32>(Turns);
		}

		// Both absent for most lights.
		double Cone = 0;
		if (Object.TryGetNumberField(TEXT("cone_degrees"), Cone))
		{
			if (!(Cone >= 1 && Cone <= 180))
			{
				return false;
			}
			Out.ConeDegrees = Cone;
		}
		const TArray<TSharedPtr<FJsonValue>>* Size = nullptr;
		if (Object.TryGetArrayField(TEXT("size"), Size))
		{
			double Width = 0, Depth = 0;
			if (Size->Num() != 2 || !(*Size)[0]->TryGetNumber(Width) || !(*Size)[1]->TryGetNumber(Depth) ||
				!(Width > 0) || !(Depth > 0))
			{
				return false;
			}
			Out.SizeCm = FVector2D(Width / NmPerCm, Depth / NmPerCm);
		}
		return true;
	}

	void ShapeLight(ULocalLightComponent& Component, const FLight& Light)
	{
		if (USpotLightComponent* Spot = Cast<USpotLightComponent>(&Component))
		{
			// scene.json has the whole beam; the engine takes half of it.
			Spot->OuterConeAngle = static_cast<float>(
				FMath::Min(Light.ConeDegrees.Get(DefaultConeDegrees) / 2, MaxHalfConeDegrees));
		}
		if (URectLightComponent* Rect = Cast<URectLightComponent>(&Component); Rect && Light.SizeCm)
		{
			// Turned to look down, the source's height lies along world X and
			// its width along Y.
			Rect->SourceHeight = static_cast<float>(Light.SizeCm->X);
			Rect->SourceWidth = static_cast<float>(Light.SizeCm->Y);
		}
	}

	bool MakeGlows(const FScene& Scene, const FModelSet& Models, const TMap<FString, USceneComponent*>& Elements,
		TMap<FString, FGlow>& Out)
	{
		for (const FLight& Light : Scene.Lights)
		{
			const FElement* Element = Scene.Elements.FindByPredicate(
				[&](const FElement& E) { return E.Id == Light.Id; });
			UStaticMeshComponent* Component = Cast<UStaticMeshComponent>(Elements.FindRef(Light.Id));
			// Only a catalog fixture: a model file's names say nothing.
			const FModelSet::FEntry* Entry = Element && Element->bFixture ? Models.Find(Element->Mesh) : nullptr;
			if (!Component || !Entry)
			{
				continue;
			}
			FGlow Glow;
			for (int32 S = 0; S < Entry->Model.Sections.Num(); ++S)
			{
				const FModelSection& Section = Entry->Model.Sections[S];
				const FModelMaterial& Source = Entry->Model.Materials[Section.Material];
				if (Source.Name != TEXT("lens") && Source.Name != TEXT("tube"))
				{
					continue;
				}
				UMaterialInterface* Base = LoadObject<UMaterialInterface>(
					nullptr, TEXT("/ArchVizBridge/M_ArchVizEmissive.M_ArchVizEmissive"));
				if (!Base)
				{
					return false;
				}
				// Each occurrence has its own: a preset turns one off.
				UMaterialInstanceDynamic* Material = UMaterialInstanceDynamic::Create(Base, Component);
				Material->SetVectorParameterValue(TEXT("Color"), Source.BaseColor);
				Material->SetScalarParameterValue(TEXT("Roughness"), Source.Roughness);
				Component->SetMaterial(S, Material);
				Glow.Materials.Add(Material);
				Glow.Area += LitArea(Section);
			}
			if (Glow.Area > 0)
			{
				SetGlow(Glow, Light.Lumens, Light.Kelvin, true);
				Out.Add(Light.Id, MoveTemp(Glow));
			}
		}
		return true;
	}

	void SetGlow(const FGlow& Glow, double Lumens, double Kelvin, bool bOn)
	{
		// A diffuse surface of luminance L and area A gives off pi L A lumens.
		const double Luminance = bOn && Glow.Area > 0 ? Lumens / (UE_DOUBLE_PI * Glow.Area) : 0;
		const FLinearColor Color = FLinearColor::MakeFromColorTemperature(static_cast<float>(Kelvin));
		for (UMaterialInstanceDynamic* Material : Glow.Materials)
		{
			Material->SetVectorParameterValue(TEXT("Emissive"), Color);
			Material->SetScalarParameterValue(TEXT("Luminance"), static_cast<float>(Luminance));
		}
	}
}
